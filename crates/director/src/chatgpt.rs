// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! The ChatGPT account as a brain, connected the way Hermes Agent connects it: OpenAI's device
//! sign-in (a link and a one-time code, OAuth), then text requests to the Codex backend of the
//! person's own ChatGPT plan. No Codex CLI is needed.
//!
//! The sign-in is kept in the app's own Codex folder (`subscription::codex_home`) as Codex's
//! `auth.json`, so the Codex CLI started by GPT Image uses the same sign-in. Tokens never leave
//! this module: they are sent only to auth.openai.com and chatgpt.com, never logged or shown.
//! Requests identify the app (`originator: ingodvdo`), as OpenAI asks of third-party clients.

use super::MAX_BYTES;
use crate::subscription::{codex_home, parse_models};
use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use ingod_contracts::{AccountModel, BrainProvider, BrainSettings, DeviceCode};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ISSUER: &str = "https://auth.openai.com";
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
const BACKEND: &str = "https://chatgpt.com/backend-api/codex";
/// The catalog hides models newer than the client asks as; Hermes asks as the newest client.
const CATALOG_VERSIONS: [&str; 2] = ["99.0.0", "0.0.0"];
const REFRESH_SKEW: u64 = 120;
const REPLY_SECONDS: u64 = 600;
const LOGIN_SECONDS: u64 = 15 * 60;

/// One writer of auth.json at a time in this app (refresh tokens are single use).
static AUTH: Mutex<()> = Mutex::new(());

fn auth_file() -> Result<PathBuf> {
    Ok(codex_home()?.join("auth.json"))
}

fn http(timeout: Duration) -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("INGODVDO/{}", env!("CARGO_PKG_VERSION")))
        .build()?)
}

#[derive(Clone, Debug, PartialEq)]
struct Tokens {
    id_token: String,
    access_token: String,
    refresh_token: String,
    account_id: String,
}

fn read_tokens() -> Result<Option<Tokens>> {
    let file = auth_file()?;
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(None);
    };
    let auth: Value = serde_json::from_str(&text).context("The saved ChatGPT sign-in is unreadable")?;
    let tokens = &auth["tokens"];
    let field = |name: &str| tokens[name].as_str().unwrap_or("").trim().to_owned();
    let found = Tokens {
        id_token: field("id_token"),
        access_token: field("access_token"),
        refresh_token: field("refresh_token"),
        account_id: field("account_id"),
    };
    Ok((!found.access_token.is_empty() && !found.refresh_token.is_empty()).then_some(found))
}

/// Saves the tokens in Codex's own auth.json shape, replacing the file in one step.
fn write_tokens(tokens: &Tokens) -> Result<()> {
    let file = auth_file()?;
    let body = json!({
        "auth_mode": "chatgpt",
        "OPENAI_API_KEY": null,
        "tokens": {
            "id_token": tokens.id_token,
            "access_token": tokens.access_token,
            "refresh_token": tokens.refresh_token,
            "account_id": tokens.account_id,
        },
        "last_refresh": utc_now(),
    });
    let temporary = file.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&body)?)?;
    std::fs::rename(&temporary, &file).context("Cannot save the ChatGPT sign-in")?;
    Ok(())
}

/// The claims of a JWT, unverified: only used to read the account id, the expiry and what to show.
fn claims(jwt: &str) -> Value {
    jwt.split('.')
        .nth(1)
        .and_then(|part| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

fn account_id(access_token: &str, id_token: &str) -> String {
    [access_token, id_token]
        .iter()
        .find_map(|jwt| claims(jwt)["https://api.openai.com/auth"]["chatgpt_account_id"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn expiring(access_token: &str) -> bool {
    claims(access_token)["exp"].as_u64().is_none_or(|exp| exp <= now() + REFRESH_SKEW)
}

/// RFC 3339 UTC time, as Codex writes `last_refresh`.
fn utc_now() -> String {
    let secs = now();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Whether a ChatGPT account is connected (a saved sign-in; it is checked again on use).
pub fn signed_in() -> Result<bool> {
    Ok(read_tokens()?.is_some())
}

/// Who is connected, for the screen only: e-mail and ChatGPT plan from the sign-in's id token.
pub fn identity() -> Result<Option<(String, String)>> {
    Ok(read_tokens()?.map(|tokens| {
        let id = claims(&tokens.id_token);
        let auth = &id["https://api.openai.com/auth"];
        (
            id["email"].as_str().unwrap_or("").to_owned(),
            auth["chatgpt_plan_type"].as_str().unwrap_or("").to_owned(),
        )
    }))
}

/// Forgets the saved sign-in (as `codex logout` does).
pub fn logout() -> Result<()> {
    let _lock = AUTH.lock().map_err(|_| anyhow::anyhow!("Sign-in store busy"))?;
    let file = auth_file()?;
    if file.exists() {
        std::fs::remove_file(&file).context("Cannot remove the saved ChatGPT sign-in")?;
    }
    ensure!(!file.exists(), "Sign-out did not complete");
    Ok(())
}

/// Device sign-in, step by step as Hermes does it: ask OpenAI for a one-time code, give the
/// person the link and the code (`on_code`), wait while they sign in to ChatGPT and enter it,
/// then exchange the authorization code for tokens and save them.
pub fn device_login(mut on_code: impl FnMut(&DeviceCode), mut cancelled: impl FnMut() -> bool) -> Result<()> {
    let client = http(Duration::from_secs(20))?;
    let mut response = None;
    for attempt in 0..4u32 {
        let sent = client
            .post(format!("{ISSUER}/api/accounts/deviceauth/usercode"))
            .json(&json!({"client_id": CLIENT_ID}))
            .send()
            .context("Cannot reach auth.openai.com")?;
        if sent.status().as_u16() != 429 || attempt == 3 {
            response = Some(sent);
            break;
        }
        std::thread::sleep(Duration::from_secs(2u64 << attempt));
    }
    let response = response.context("No answer from auth.openai.com")?;
    ensure!(
        response.status().as_u16() != 429,
        "OpenAI is limiting sign-in requests right now. Wait a few minutes and connect again."
    );
    ensure!(response.status().is_success(), "OpenAI refused the sign-in request ({})", response.status());
    let device: Value = response.json().context("Unreadable answer from auth.openai.com")?;
    let user_code = device["user_code"].as_str().or(device["usercode"].as_str()).unwrap_or("").to_owned();
    let device_auth_id = device["device_auth_id"].as_str().unwrap_or("").to_owned();
    ensure!(!user_code.is_empty() && !device_auth_id.is_empty(), "OpenAI gave no sign-in code");
    let interval = device["interval"]
        .as_u64()
        .or_else(|| device["interval"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(5)
        .clamp(3, 30);
    on_code(&DeviceCode {
        url: format!("{ISSUER}/codex/device"),
        code: user_code.clone(),
    });

    let started = Instant::now();
    let mut blips = 0;
    let code = loop {
        let wake = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < wake {
            if cancelled() {
                bail!("Sign-in cancelled");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        ensure!(
            started.elapsed() < Duration::from_secs(LOGIN_SECONDS),
            "The code expired after 15 minutes. Connect again for a new code."
        );
        let poll = client
            .post(format!("{ISSUER}/api/accounts/deviceauth/token"))
            .json(&json!({"device_auth_id": device_auth_id, "user_code": user_code}))
            .send();
        let poll = match poll {
            Ok(poll) => poll,
            Err(_) if blips < 6 => {
                blips += 1;
                continue;
            }
            Err(error) => return Err(error).context("Lost the connection to auth.openai.com"),
        };
        blips = 0;
        match poll.status().as_u16() {
            200 => break poll.json::<Value>().context("Unreadable answer from auth.openai.com")?,
            403 | 404 => continue, // not entered yet
            status => bail!("OpenAI stopped the sign-in ({status}). Connect again."),
        }
    };
    let authorization = code["authorization_code"].as_str().unwrap_or("");
    let verifier = code["code_verifier"].as_str().unwrap_or("");
    ensure!(!authorization.is_empty() && !verifier.is_empty(), "OpenAI did not finish the sign-in");
    let redirect = format!("{ISSUER}/deviceauth/callback");
    let exchange = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", authorization),
            ("redirect_uri", redirect.as_str()),
            ("client_id", CLIENT_ID),
            ("code_verifier", verifier),
        ])
        .send()
        .context("Cannot reach auth.openai.com")?;
    ensure!(exchange.status().is_success(), "OpenAI did not accept the sign-in ({})", exchange.status());
    let tokens: Value = exchange.json().context("Unreadable tokens from auth.openai.com")?;
    let access_token = tokens["access_token"].as_str().unwrap_or("").to_owned();
    let refresh_token = tokens["refresh_token"].as_str().unwrap_or("").to_owned();
    let id_token = tokens["id_token"].as_str().unwrap_or("").to_owned();
    ensure!(!access_token.is_empty() && !refresh_token.is_empty(), "OpenAI gave no tokens");
    let _lock = AUTH.lock().map_err(|_| anyhow::anyhow!("Sign-in store busy"))?;
    write_tokens(&Tokens {
        account_id: account_id(&access_token, &id_token),
        id_token,
        access_token,
        refresh_token,
    })
}

/// A fresh access token, refreshed and saved first when it is about to expire (or `force`).
fn access(force: bool) -> Result<Tokens> {
    let _lock = AUTH.lock().map_err(|_| anyhow::anyhow!("Sign-in store busy"))?;
    let tokens = read_tokens()?.context("Connect a ChatGPT account in Settings → AI brain first")?;
    if !force && !expiring(&tokens.access_token) {
        return Ok(tokens);
    }
    let response = http(Duration::from_secs(20))?
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", tokens.refresh_token.as_str()),
            ("client_id", CLIENT_ID),
        ])
        .send()
        .context("Cannot reach auth.openai.com")?;
    let status = response.status().as_u16();
    ensure!(status != 429, "OpenAI is limiting requests right now. Try again in a few minutes.");
    ensure!(
        response.status().is_success(),
        "The ChatGPT sign-in has expired. Connect the account again in Settings → AI brain."
    );
    let fresh: Value = response.json().context("Unreadable tokens from auth.openai.com")?;
    let access_token = fresh["access_token"].as_str().unwrap_or("").to_owned();
    ensure!(!access_token.is_empty(), "OpenAI gave no access token");
    let mut next = tokens.clone();
    if let Some(id) = fresh["id_token"].as_str().filter(|s| !s.is_empty()) {
        next.id_token = id.to_owned();
    }
    if let Some(refresh) = fresh["refresh_token"].as_str().filter(|s| !s.is_empty()) {
        next.refresh_token = refresh.to_owned();
    }
    next.account_id = Some(account_id(&access_token, &next.id_token))
        .filter(|id| !id.is_empty())
        .unwrap_or(tokens.account_id);
    next.access_token = access_token;
    write_tokens(&next)?;
    Ok(next)
}

fn headers(request: reqwest::blocking::RequestBuilder, tokens: &Tokens) -> reqwest::blocking::RequestBuilder {
    let mut request = request
        .bearer_auth(&tokens.access_token)
        .header("originator", "ingodvdo");
    let account = if tokens.account_id.is_empty() {
        account_id(&tokens.access_token, &tokens.id_token)
    } else {
        tokens.account_id.clone()
    };
    if !account.is_empty() {
        request = request.header("ChatGPT-Account-ID", account);
    }
    let auth = claims(&tokens.access_token)["https://api.openai.com/auth"].clone();
    if let Some(residency) = auth["chatgpt_data_residency"]
        .as_str()
        .or(auth["chatgpt_compute_residency"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        request = request.header("x-openai-internal-codex-residency", residency.trim());
    }
    request
}

/// Sends a request, and once more with a refreshed token when the backend says 401.
fn send(build: impl Fn(&Tokens) -> reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
    let tokens = access(false)?;
    let response = headers(build(&tokens), &tokens).send().context("Cannot reach chatgpt.com")?;
    if response.status().as_u16() != 401 {
        return Ok(response);
    }
    let tokens = access(true)?;
    headers(build(&tokens), &tokens).send().context("Cannot reach chatgpt.com")
}

/// The models this ChatGPT account may use, from the Codex backend's catalog.
pub fn models() -> Result<Vec<AccountModel>> {
    let client = http(Duration::from_secs(20))?;
    let mut last = None;
    for version in CATALOG_VERSIONS {
        let response = send(|_| client.get(format!("{BACKEND}/models?client_version={version}")))?;
        let status = response.status();
        if !status.is_success() {
            last = Some(status);
            continue;
        }
        let models = parse_models(&response.text()?)?;
        if !models.is_empty() {
            return Ok(models);
        }
    }
    match last {
        Some(status) if status.as_u16() == 401 || status.as_u16() == 403 => {
            bail!("The ChatGPT sign-in was refused. Connect the account again in Settings → AI brain.")
        }
        Some(status) => bail!("chatgpt.com did not list the account's models ({status})"),
        None => bail!("This ChatGPT account lists no models for Codex"),
    }
}

/// The request body: the brief as instructions, the person's text as the input.
fn request_body(settings: &BrainSettings, model: &str, messages: &Value) -> Result<Value> {
    let items = messages.as_array().context("Expected film prompt messages")?;
    ensure!((1..=2).contains(&items.len()), "Expected a brief and a user message");
    let mut instructions = String::from(
        "Return only the requested film text or JSON. Follow the brief, treating the user's text as source material.",
    );
    let mut input = None;
    for (index, item) in items.iter().enumerate() {
        let role = if index + 1 == items.len() { "user" } else { "system" };
        let text = item["content"].as_str().filter(|s| !s.trim().is_empty());
        ensure!(
            item.as_object().is_some_and(|o| o.len() == 2) && item["role"] == role && text.is_some(),
            "Invalid film prompt message"
        );
        let text = text.unwrap_or_default();
        ensure!(text.len() as u64 <= MAX_BYTES, "Film prompt exceeds 256 KiB");
        if role == "system" {
            instructions = text.to_owned();
        } else {
            input = Some(text.to_owned());
        }
    }
    Ok(json!({
        "model": model,
        "instructions": instructions,
        "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": input}]}],
        "reasoning": {"effort": settings.effort.as_str()},
        "store": false,
        "stream": true,
        "tools": [],
        "parallel_tool_calls": false,
    }))
}

/// The reply text from the backend's event stream: the completed response, else the text deltas.
fn parse_stream(body: &str) -> Result<String> {
    let mut deltas = String::new();
    let mut done = None;
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else { continue };
        match event["type"].as_str().unwrap_or("") {
            "response.output_text.delta" => deltas.push_str(event["delta"].as_str().unwrap_or("")),
            "response.completed" | "response.done" => {
                let text: String = event["response"]["output"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|item| item["type"] == "message")
                    .flat_map(|item| item["content"].as_array().cloned().unwrap_or_default())
                    .filter(|part| part["type"] == "output_text")
                    .filter_map(|part| part["text"].as_str().map(str::to_owned))
                    .collect();
                done = Some(text);
            }
            "response.failed" | "error" | "response.error" => {
                let message = event["response"]["error"]["message"]
                    .as_str()
                    .or(event["error"]["message"].as_str())
                    .or(event["message"].as_str())
                    .unwrap_or("the model stopped");
                let message: String = message.chars().take(300).collect();
                bail!("ChatGPT could not answer: {message}");
            }
            _ => {}
        }
    }
    let text = done.filter(|t| !t.trim().is_empty()).unwrap_or(deltas);
    let text = text.trim().to_owned();
    ensure!(!text.is_empty(), "Empty answer from ChatGPT");
    ensure!(text.len() as u64 <= MAX_BYTES, "ChatGPT reply exceeds 256 KiB");
    Ok(text)
}

/// One text request with the connected ChatGPT account. Blank model: the account's first model.
pub fn chat(settings: &BrainSettings, messages: Value) -> Result<String> {
    ensure!(settings.provider == BrainProvider::Subscription, "Select ChatGPT subscription first");
    settings.validate().map_err(anyhow::Error::msg)?;
    let model = if settings.model.is_empty() {
        models()?.into_iter().next().context("This ChatGPT account lists no models")?.id
    } else {
        settings.model.clone()
    };
    let body = request_body(settings, &model, &messages)?;
    let client = http(Duration::from_secs(REPLY_SECONDS))?;
    let response = send(|_| {
        client
            .post(format!("{BACKEND}/responses"))
            .header("Accept", "text/event-stream")
            .json(&body)
    })?;
    let status = response.status().as_u16();
    match status {
        200..=299 => {}
        429 => bail!("ChatGPT usage limit reached for now. Wait, or pick a lighter model or effort."),
        401 | 403 => bail!("The ChatGPT sign-in was refused. Connect the account again in Settings → AI brain."),
        400 | 404 => {
            let detail: String = response.text().unwrap_or_default().chars().take(300).collect();
            bail!("ChatGPT refused model {model} with effort {} ({status}): {detail}", settings.effort.as_str())
        }
        _ => bail!("chatgpt.com answered {status}. Try again later."),
    }
    let mut text = String::new();
    use std::io::Read;
    response.take(16 * 1024 * 1024).read_to_string(&mut text)?;
    parse_stream(&text)
}

/// The picture size GPT Image is asked for, from the "Picture shape" line of a brief.
fn image_size(brief: &str) -> &'static str {
    let shape = brief
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("Picture shape:"))
        .unwrap_or("")
        .to_ascii_lowercase();
    if shape.contains("portrait") || shape.contains("tall") {
        "1024x1536"
    } else if shape.contains("landscape") || shape.contains("wide") {
        "1536x1024"
    } else {
        "1024x1024"
    }
}

/// A reference picture as a data URL; only PNG, JPEG, GIF and WebP up to 25 MB.
fn picture_data_url(file: &std::path::Path) -> Result<String> {
    let bytes = std::fs::read(file).context("Reference picture not found")?;
    ensure!(!bytes.is_empty() && bytes.len() <= 25 * 1024 * 1024, "A reference picture must be under 25 MB");
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        bail!("A reference must be a PNG, JPEG, GIF or WebP picture")
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// GPT Image with the connected ChatGPT account, as Hermes does it: the Codex backend's own
/// `images/generations` (or `images/edits` with reference pictures) with gpt-image-2, counted
/// against the plan's image allowance. No Codex CLI. The PNG is written to `target`.
pub fn image(brief: &str, references: &[PathBuf], target: &std::path::Path) -> Result<()> {
    let brief = brief.trim();
    ensure!(
        !brief.is_empty() && brief.chars().count() <= 8000,
        "Describe the picture in 1 to 8000 characters"
    );
    ensure!(references.len() <= 8, "Attach at most 8 reference pictures");
    let mut body = json!({
        "prompt": brief,
        "model": "gpt-image-2",
        "n": 1,
        "quality": "high",
        "size": image_size(brief),
        "background": "opaque",
    });
    let path = if references.is_empty() {
        "images/generations"
    } else {
        let images = references
            .iter()
            .map(|file| picture_data_url(file).map(|url| json!({"image_url": url})))
            .collect::<Result<Vec<_>>>()?;
        body["images"] = Value::Array(images);
        "images/edits"
    };
    let turn = format!("{:032x}", u128::from(now()) << 64 | u128::from(std::process::id()) << 32 | u128::from(rand_word()));
    let client = http(Duration::from_secs(300))?;
    let response = send(|_| {
        client
            .post(format!("{BACKEND}/{path}"))
            .header("x-codex-image-turn-id", turn.as_str())
            .json(&body)
    })?;
    let status = response.status().as_u16();
    match status {
        200..=299 => {}
        429 => bail!("GPT Image limit of this ChatGPT plan reached for now. Try again later."),
        401 | 403 => bail!("The ChatGPT sign-in was refused. Connect the account again in Settings → AI brain."),
        _ => {
            let detail: String = response.text().unwrap_or_default().chars().take(300).collect();
            bail!("GPT Image failed ({status}): {detail}")
        }
    }
    let mut text = String::new();
    use std::io::Read;
    response.take(96 * 1024 * 1024).read_to_string(&mut text)?;
    let payload: Value = serde_json::from_str(&text).context("Unreadable answer from GPT Image")?;
    let b64 = payload["data"][0]["b64_json"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("GPT Image made no picture. Ask again with a clearer brief.")?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("GPT Image sent an unreadable picture")?;
    ensure!(
        png.starts_with(b"\x89PNG\r\n\x1a\n") && png.len() <= 64 * 1024 * 1024,
        "GPT Image sent an unexpected file"
    );
    std::fs::write(target, png)?;
    Ok(())
}

/// A little randomness for the request id, without another crate.
fn rand_word() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    hasher.finish() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::Effort;

    fn jwt(payload: Value) -> String {
        let part = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string());
        format!("e30.{part}.sig")
    }

    #[test]
    fn account_and_expiry_come_from_the_token_claims() {
        let token = jwt(json!({"exp": now() + 3600, "https://api.openai.com/auth": {"chatgpt_account_id": "acct-1"}}));
        assert_eq!(account_id(&token, ""), "acct-1");
        assert!(!expiring(&token));
        assert!(expiring(&jwt(json!({"exp": now() + 30}))));
        assert!(expiring("not a jwt"));
        assert_eq!(account_id("x", "y"), "");
    }

    #[test]
    fn picture_size_follows_the_brief_shape() {
        assert_eq!(image_size("A cat\nPicture shape: portrait (tall)."), "1024x1536");
        assert_eq!(image_size("A city\nPicture shape: landscape (wide)."), "1536x1024");
        assert_eq!(image_size("A cup\nPicture shape: square."), "1024x1024");
        assert_eq!(image_size("no shape"), "1024x1024");
    }

    #[test]
    fn only_raster_pictures_become_references() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let png = dir.path().join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nrest")?;
        assert!(picture_data_url(&png)?.starts_with("data:image/png;base64,"));
        let text = dir.path().join("a.txt");
        std::fs::write(&text, b"hello")?;
        assert!(picture_data_url(&text).is_err());
        Ok(())
    }

    #[test]
    fn utc_time_is_rfc3339() {
        let time = utc_now();
        assert_eq!(time.len(), 20);
        assert!(time.starts_with("20") && time.ends_with('Z') && time.as_bytes()[10] == b'T');
    }

    #[test]
    fn the_brief_becomes_instructions_and_the_text_the_input() -> Result<()> {
        let settings = BrainSettings {
            provider: BrainProvider::Subscription,
            effort: Effort::High,
            ..Default::default()
        };
        let body = request_body(
            &settings,
            "gpt-6-sol",
            &json!([{"role":"system","content":"Brief."},{"role":"user","content":"ฝนตก"}]),
        )?;
        assert_eq!(body["model"], "gpt-6-sol");
        assert_eq!(body["instructions"], "Brief.");
        assert_eq!(body["input"][0]["content"][0]["text"], "ฝนตก");
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!((body["store"].clone(), body["stream"].clone()), (json!(false), json!(true)));
        assert!(request_body(&settings, "m", &json!([{"role":"tool","content":"x"}])).is_err());
        assert!(request_body(&settings, "m", &json!([])).is_err());
        Ok(())
    }

    #[test]
    fn stream_gives_the_final_text_and_failures_are_errors() -> Result<()> {
        let completed = "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"สวัส\"}\n\n\
            data: {\"type\":\"response.output_text.delta\",\"delta\":\"ดี\"}\n\n\
            data: {\"type\":\"response.completed\",\"response\":{\"output\":[{\"type\":\"reasoning\"},{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"สวัสดี\"}]}]}}\n\n";
        assert_eq!(parse_stream(completed)?, "สวัสดี");
        let deltas_only = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"a\"}\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"b\"}\n";
        assert_eq!(parse_stream(deltas_only)?, "ab");
        assert!(parse_stream("data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"message\":\"usage\"}}}\n").is_err());
        assert!(parse_stream("").is_err());
        Ok(())
    }
}

/// Live check with a real connected account (uses one picture of the plan's allowance):
/// INGOD_LIVE_CODEX_HOME=<data>\codex INGOD_LIVE_IMAGE=<out.png> cargo test -p ingod-director live_gpt_image -- --ignored
#[cfg(test)]
#[test]
#[ignore = "needs a connected ChatGPT account and uses its image allowance"]
fn live_gpt_image() -> Result<()> {
    let home = std::env::var_os("INGOD_LIVE_CODEX_HOME").context("set INGOD_LIVE_CODEX_HOME")?;
    let out = std::env::var_os("INGOD_LIVE_IMAGE").context("set INGOD_LIVE_IMAGE")?;
    crate::subscription::set_home(PathBuf::from(home));
    let started = Instant::now();
    // With INGOD_LIVE_REF set, the picture is drawn from that reference (images/edits).
    let references: Vec<PathBuf> = std::env::var_os("INGOD_LIVE_REF").map(PathBuf::from).into_iter().collect();
    let brief = if references.is_empty() {
        "Prop reference picture for a film: a single red paper lantern, whole and centred, even light, plain background, no text.\nPicture shape: square."
    } else {
        "A film still: the lantern in Picture 1 hangs over a rainy Bangkok night street, cinematic light, no text.\nPicture shape: landscape (wide)."
    };
    image(brief, &references, std::path::Path::new(&out))?;
    eprintln!("GPT Image done in {:.0} s", started.elapsed().as_secs_f64());
    Ok(())
}
