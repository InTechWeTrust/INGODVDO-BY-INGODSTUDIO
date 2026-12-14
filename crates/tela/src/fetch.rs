// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! One verified download for every file the app fetches (models, runtimes, CUDA DLLs).
//!
//! A connection that stops sending is dropped after [`STALL`] and the download resumes where it
//! stopped (HTTP `Range`), so a stalled transfer neither hangs for hours nor starts over. The bytes
//! are written in order and hashed as they arrive; the size and SHA-256 are checked at the end.

use anyhow::{Context, Result, bail, ensure};
use reqwest::{StatusCode, blocking::Client, header::RANGE};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// No data for this long: drop the connection and resume.
pub const STALL: Duration = Duration::from_secs(60);
/// Failed attempts in a row (with nothing received in between) before giving up.
const ATTEMPTS: u32 = 6;

enum Attempt {
    /// The server ended the body; check what arrived.
    Ended,
    /// A network problem (or a stall) worth another try.
    Retry(anyhow::Error),
}

/// Download `url` into `out` (empty, opened for writing) and check `bytes` and `sha256`.
/// `progress` gets the bytes received so far; an error from it stops the download at once.
pub fn fetch_verified(
    client: &Client,
    url: &str,
    bytes: u64,
    sha256: &str,
    out: &mut File,
    mut progress: impl FnMut(u64) -> Result<()>,
) -> Result<()> {
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut failures = 0u32;
    progress(0)?;
    loop {
        let before = received;
        let mut request = client.get(url);
        if received > 0 {
            request = request.header(RANGE, format!("bytes={received}-"));
        }
        let outcome = match request.send() {
            Err(error) => Attempt::Retry(error.without_url().into()),
            Ok(response) => {
                let status = response.status();
                if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
                    Attempt::Retry(anyhow::anyhow!("The server answered {status}"))
                } else {
                    let response = response.error_for_status().map_err(|e| e.without_url())?;
                    if received > 0 && response.status() != StatusCode::PARTIAL_CONTENT {
                        // The server cannot resume: start this file again from its first byte.
                        received = 0;
                        hasher = Sha256::new();
                        out.set_len(0)?;
                        out.seek(SeekFrom::Start(0))?;
                    }
                    if received == 0 {
                        ensure!(
                            response.content_length().is_none_or(|len| len == bytes),
                            "The published file size changed"
                        );
                    }
                    receive(response, bytes, &mut received, &mut hasher, out, &mut progress)?
                }
            }
        };
        match outcome {
            Attempt::Ended => break,
            Attempt::Retry(error) => {
                failures = if received > before { 1 } else { failures + 1 };
                if failures >= ATTEMPTS {
                    return Err(error.context(format!("Download failed {ATTEMPTS} times in a row")));
                }
                thread::sleep(Duration::from_secs(2 * u64::from(failures)));
            }
        }
    }
    ensure!(
        received == bytes && format!("{:x}", hasher.finalize()) == sha256,
        "The download failed its size or SHA-256 check"
    );
    out.flush()?;
    out.sync_all()?;
    progress(bytes)
}

/// Read one response body on its own thread, so a silent connection is noticed after [`STALL`].
fn receive(
    mut response: reqwest::blocking::Response,
    bytes: u64,
    received: &mut u64,
    hasher: &mut Sha256,
    out: &mut File,
    progress: &mut impl FnMut(u64) -> Result<()>,
) -> Result<Attempt> {
    let (sender, chunks) = mpsc::sync_channel::<std::io::Result<Vec<u8>>>(8);
    thread::spawn(move || {
        loop {
            let mut buffer = vec![0u8; 1024 * 1024];
            let result = response.read(&mut buffer).map(|len| {
                buffer.truncate(len);
                buffer
            });
            let last = !matches!(&result, Ok(chunk) if !chunk.is_empty());
            // The reader stops as soon as nobody listens (a stall was declared, or an error).
            if sender.send(result).is_err() || last {
                break;
            }
        }
    });
    let mut shown = Instant::now();
    loop {
        match chunks.recv_timeout(STALL) {
            Ok(Ok(chunk)) if chunk.is_empty() && *received < bytes => {
                return Ok(Attempt::Retry(anyhow::anyhow!("The connection ended early; resuming")));
            }
            Ok(Ok(chunk)) if chunk.is_empty() => return Ok(Attempt::Ended),
            Ok(Ok(chunk)) => {
                *received += chunk.len() as u64;
                ensure!(*received <= bytes, "The download is larger than the published file");
                hasher.update(&chunk);
                out.write_all(&chunk).context("Cannot write the download")?;
                if shown.elapsed() >= Duration::from_millis(400) {
                    progress(*received)?;
                    shown = Instant::now();
                }
            }
            Ok(Err(error)) => return Ok(Attempt::Retry(error.into())),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Ok(Attempt::Retry(anyhow::anyhow!(
                    "No data for {} s; resuming",
                    STALL.as_secs()
                )));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("The download reader stopped unexpectedly")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };

    /// A tiny HTTP server: the first connection sends half the body and then goes silent (or
    /// closes), the next one serves the rest from the `Range` it is asked for.
    fn server(body: &'static [u8], silent: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            for (index, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut start = 0usize;
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line.trim().is_empty() {
                            break;
                        }
                        if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            start = range.trim().trim_end_matches('-').parse().unwrap();
                        }
                    }
                    if index == 0 {
                        let half = body.len() / 2;
                        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
                        stream.write_all(&body[..half]).unwrap();
                        stream.flush().unwrap();
                        if silent {
                            thread::sleep(Duration::from_secs(600));
                        }
                        return;
                    }
                    let rest = &body[start..];
                    write!(
                        stream,
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\n\r\n",
                        rest.len(),
                        start,
                        body.len() - 1,
                        body.len()
                    )
                    .unwrap();
                    stream.write_all(rest).unwrap();
                });
            }
        });
        format!("http://{address}/file")
    }

    fn check(silent: bool) -> Result<()> {
        static BODY: [u8; 300_000] = [7u8; 300_000];
        let url = server(&BODY, silent);
        let sha = format!("{:x}", Sha256::digest(BODY));
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("file");
        let mut out = File::create(&path)?;
        let client = Client::builder().build()?;
        fetch_verified(&client, &url, BODY.len() as u64, &sha, &mut out, |_| Ok(()))?;
        assert_eq!(std::fs::read(&path)?, BODY);
        Ok(())
    }

    #[test]
    fn a_dropped_connection_resumes_where_it_stopped() -> Result<()> {
        check(false)
    }

    #[test]
    #[ignore = "waits out the 60 s stall"]
    fn a_silent_connection_is_dropped_and_resumed() -> Result<()> {
        check(true)
    }
}
