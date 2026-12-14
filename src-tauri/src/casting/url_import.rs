// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Direct public HTTPS media only. No browser session, URL logging, cookies, proxy or playlists.
use super::*;
use ingod_contracts::Settings;
use reqwest::{
    Url,
    blocking::{Client, Response},
    header::{CONTENT_TYPE, LOCATION},
    redirect::Policy,
};
use std::{
    fs::File,
    io::{Read, Write},
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;
static IMPORT: Mutex<()> = Mutex::new(());

pub(super) fn approved(url: &str, consent: bool) -> Result<Url> {
    ensure!(
        consent,
        "Confirm that you have permission to import this video and allow the HTTPS request"
    );
    validate_url(url.trim())
}

pub(super) fn redirect(url: &Url, location: &str) -> Result<Url> {
    ensure!(
        location.len() <= 4096
            && !location.contains('\\')
            && !location.chars().any(char::is_control),
        "Invalid redirect"
    );
    let next = url
        .join(location)
        .map_err(|_| anyhow::anyhow!("Invalid redirect URL"))?;
    validate_url(next.as_str())
}

pub(super) fn validate_url(text: &str) -> Result<Url> {
    ensure!(
        text.len() <= 4096 && !text.contains('\\') && !text.chars().any(char::is_control),
        "Invalid video URL"
    );
    let url = Url::parse(text).map_err(|_| anyhow::anyhow!("Invalid HTTPS video URL"))?;
    ensure!(
        url.scheme() == "https"
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        "Only public HTTPS links without credentials on port 443 are allowed"
    );
    let name = url.domain().context("Use a public hostname")?;
    let tld = name.rsplit('.').next().unwrap_or("");
    ensure!(
        name.contains('.')
            && name.len() <= 253
            && name.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            && !matches!(
                tld,
                "localhost"
                    | "local"
                    | "internal"
                    | "lan"
                    | "onion"
                    | "home"
                    | "arpa"
                    | "test"
                    | "invalid"
            ),
        "Use a public hostname"
    );
    Ok(url)
}

pub(super) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !matches!(
            v.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 168, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
                | [168, 63, 129, 16]
        ),
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..=0x3fff).contains(&a)
                && !(a == 0x2001 && (b <= 0x01ff || b == 0x0db8))
                && a != 0x2002
                && !(a == 0x3fff && b <= 0x0fff)
        }
    }
}

/// Re-resolve and pin *each* hop. Reject mixed internal/external answers.
fn get(url: &Url, deadline: Instant) -> Result<Response> {
    let host = url.domain().context("Missing host")?;
    let peers: Vec<SocketAddr> = (host, 443)
        .to_socket_addrs()
        .map_err(|_| anyhow::anyhow!("Cannot resolve video host"))?
        .collect();
    ensure!(
        !peers.is_empty() && peers.iter().all(|p| public(p.ip())),
        "Video host is not public"
    );
    let time = deadline
        .checked_duration_since(Instant::now())
        .context("Video import timed out")?;
    let response = Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(Policy::none())
        .resolve_to_addrs(host, &peers)
        .connect_timeout(Duration::from_secs(10))
        .timeout(time)
        .build()?
        .get(url.clone())
        .header("Accept", "video/*,application/octet-stream")
        .send()
        .map_err(|_| anyhow::anyhow!("Cannot download the HTTPS video"))?;
    ensure!(
        response
            .remote_addr()
            .is_some_and(|peer| peers.contains(&peer)),
        "Unexpected video host"
    );
    Ok(response)
}

fn fetch(mut url: Url) -> Result<Response> {
    let deadline = Instant::now() + Duration::from_secs(120);
    for _ in 0..=MAX_REDIRECTS {
        let response = get(&url, deadline)?;
        match response.status().as_u16() {
            200 => {
                let mime = response
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.split(';').next())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                ensure!(
                    matches!(
                        mime.as_str(),
                        "video/mp4"
                            | "video/quicktime"
                            | "video/webm"
                            | "video/x-matroska"
                            | "application/octet-stream"
                    ),
                    "Choose a direct MP4, MOV, WebM or MKV video link"
                );
                return Ok(response);
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|l| l.to_str().ok())
                    .context("Invalid redirect")?;
                url = redirect(&url, location)?;
            }
            _ => anyhow::bail!(
                "Video download failed (HTTP {})",
                response.status().as_u16()
            ),
        }
    }
    anyhow::bail!("Too many redirects")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Container {
    Mp4,
    QuickTime,
    Matroska,
}

impl Container {
    fn demux(self) -> &'static str {
        match self {
            Self::Mp4 | Self::QuickTime => "mov",
            Self::Matroska => "matroska",
        }
    }

    fn output(self) -> &'static str {
        match self {
            Self::Mp4 => "guide.mp4",
            Self::QuickTime => "guide.mov",
            Self::Matroska => "guide.mkv",
        }
    }
}

pub(super) fn stream(
    mut reader: impl Read,
    mut writer: impl Write,
    declared: Option<u64>,
    limit: u64,
) -> Result<Container> {
    ensure!(
        declared.is_none_or(|bytes| bytes <= limit),
        "Video exceeds 256 MiB"
    );
    let mut header = [0; 12];
    reader
        .read_exact(&mut header)
        .map_err(|_| anyhow::anyhow!("Missing video header"))?;
    let container = if &header[4..12] == b"ftypqt  " {
        Container::QuickTime
    } else if &header[4..8] == b"ftyp" {
        Container::Mp4
    } else if header.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Container::Matroska
    } else {
        anyhow::bail!("Unrecognized video file")
    };
    writer.write_all(&header)?;
    let mut bytes = header.len() as u64;
    let mut block = [0; 64 * 1024];
    loop {
        let count = reader
            .read(&mut block)
            .map_err(|_| anyhow::anyhow!("Video transfer interrupted"))?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        ensure!(bytes <= limit, "Video exceeds 256 MiB");
        writer.write_all(&block[..count])?;
    }
    ensure!(
        declared.is_none_or(|size| size == bytes),
        "Incomplete video file"
    );
    writer.flush()?;
    Ok(container)
}

pub(super) struct Download {
    directory: tempfile::TempDir,
    container: Container,
}
pub(super) fn download(desktop: &Desktop, url: Url) -> Result<Download> {
    let _guard = IMPORT
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Another guide import is in progress"))?;
    let response = fetch(url)?;
    let length = response.content_length();
    let directory = tempfile::Builder::new()
        .prefix("guide-")
        .tempdir_in(&desktop.temp)?;
    let file = File::create_new(directory.path().join("source.part"))?;
    let container = stream(response, file, length, MAX_BYTES)?;
    Ok(Download {
        directory,
        container,
    })
}

impl Download {
    /// Force a single local demuxer and discard metadata, attachments and extra streams.
    pub(super) fn checked_video(
        &self,
        settings: &Settings,
        media: &ingod_media::Media,
    ) -> Result<PathBuf> {
        let output = self.directory.path().join(self.container.output());
        let mut command = Command::new(&settings.ffmpeg_binary);
        command
            .current_dir(self.directory.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-n",
                "-protocol_whitelist",
                "file",
                "-f",
                self.container.demux(),
            ]);
        if self.container.demux() == "mov" {
            command.args(["-enable_drefs", "0", "-use_absolute_path", "0"]);
        }
        command
            .args([
                "-i",
                "source.part",
                "-map",
                "0:V:0",
                "-map",
                "0:a:0?",
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-c",
                "copy",
                "-fs",
            ])
            .arg((MAX_BYTES + 1).to_string())
            .arg(&output);
        let exit = ingod_process::run(&mut command, Duration::from_secs(60), || Ok(false))?;
        ensure!(
            exit.success() && output.metadata()?.len() <= MAX_BYTES,
            "Failed to verify or normalize the video"
        );
        let info = media.probe(&output, self.directory.path())?;
        ensure!(
            info.video
                && info.video_end.is_finite()
                && info.video_end > 0.0
                && (1..=8192).contains(&info.width)
                && (1..=8192).contains(&info.height)
                && info.fps.is_some_and(|f| f <= 240.0),
            "Missing or invalid video stream"
        );
        media.first_frame(&output, self.directory.path())?;
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires CPU-only INGOD_TEST_FFMPEG and INGOD_TEST_FFPROBE"]
    fn quicktime_preserves_prores_and_pcm() -> Result<()> {
        let settings = Settings {
            ffmpeg_binary: std::env::var("INGOD_TEST_FFMPEG")?,
            ffprobe_binary: std::env::var("INGOD_TEST_FFPROBE")?,
            ..Default::default()
        };
        let directory = tempfile::tempdir()?;
        let source = directory.path().join("source.part");
        let original = directory.path().join("original.mov");
        ensure!(
            Command::new(&settings.ffmpeg_binary)
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=128x96:duration=1:rate=24",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1",
                    "-c:v",
                    "prores_ks",
                    "-pix_fmt",
                    "yuv422p10le",
                    "-threads",
                    "2",
                    "-c:a",
                    "pcm_s16le",
                    "-f",
                    "mov"
                ])
                .arg(&original)
                .status()?
                .success(),
            "MOV fixture generation"
        );
        let container = stream(
            File::open(&original)?,
            File::create_new(source)?,
            None,
            MAX_BYTES,
        )?;
        let stage = Download {
            directory,
            container,
        };
        let imported = stage.checked_video(&settings, &media(&settings)?)?;
        assert_eq!(imported.extension().and_then(|v| v.to_str()), Some("mov"));
        let info = Command::new(&settings.ffprobe_binary)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name",
                "-of",
                "csv=p=0",
            ])
            .arg(&imported)
            .output()?;
        let codecs = String::from_utf8(info.stdout)?;
        assert!(info.status.success() && codecs.contains("prores") && codecs.contains("pcm_s16le"));
        Ok(())
    }

    #[test]
    #[ignore = "requires CPU-only INGOD_TEST_FFMPEG and INGOD_TEST_FFPROBE"]
    fn verify_local_containers_and_clear_temporary_downloads() -> Result<()> {
        let settings = Settings {
            ffmpeg_binary: std::env::var("INGOD_TEST_FFMPEG")?,
            ffprobe_binary: std::env::var("INGOD_TEST_FFPROBE")?,
            ..Default::default()
        };
        let media = media(&settings)?;
        let parent = tempfile::tempdir()?;
        for (format, demux) in [
            ("mp4", "mov"),
            ("matroska", "matroska"),
            ("mp4", "matroska"),
        ] {
            let folder = tempfile::tempdir_in(parent.path())?;
            let directory = folder.path().to_owned();
            let source = directory.join("source.part");
            ensure!(
                Command::new(&settings.ffmpeg_binary)
                    .args([
                        "-nostdin",
                        "-loglevel",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        "testsrc2=size=128x96:duration=1:rate=24",
                        "-f",
                        "lavfi",
                        "-i",
                        "sine=frequency=440:duration=1",
                        "-c:v",
                        "libx264",
                        "-threads",
                        "2",
                        "-c:a",
                        "aac",
                        "-f",
                        format
                    ])
                    .arg(&source)
                    .status()?
                    .success(),
                "fixture generation"
            );
            let stage = Download {
                directory: folder,
                container: if demux == "mov" {
                    Container::Mp4
                } else {
                    Container::Matroska
                },
            };
            let verified = stage.checked_video(&settings, &media);
            if format == "mp4" && demux == "matroska" {
                assert!(verified.is_err());
            } else {
                let probe = media.probe(&verified?, &directory)?;
                assert!(probe.audio && probe.video);
                assert_eq!((probe.width, probe.height), (128, 96));
            }
            drop(stage);
            assert!(!directory.exists());
        }
        Ok(())
    }
}
