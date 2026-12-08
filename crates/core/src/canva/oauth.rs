//! Canva OAuth (authorization code + PKCE S256), port of the former `canva-oauth.ts`, plus the loopback
//! listener on 127.0.0.1:3210 that receives the browser redirect in the desktop app.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, anyhow};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::config;

/// Token file format shared with the former web app (`expires_at` in epoch milliseconds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredToken {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

/// How long the loopback listener waits for the browser to come back from Canva.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const MAX_REQUEST_BYTES: usize = 16 * 1024;

const NOT_CONNECTED: &str = "Chưa kết nối Canva. Hãy bấm \"Kết nối Canva\" trên trang.";
const SESSION_EXPIRED: &str = "Phiên đăng nhập Canva đã hết hạn hoặc bị thu hồi. Hãy bấm \"Kết nối lại\" ở góc trên bên phải.";
const INVALID_STATE: &str = "Phiên đăng nhập Canva không hợp lệ hoặc đã hết hạn. Hãy bấm \"Kết nối Canva\" lại.";

/// Pending authorizations: state -> code_verifier. Kept in memory only, never sent to the browser.
fn pending_verifiers() -> &'static Mutex<HashMap<String, String>> {
    static PENDING: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Serialises refreshes: Canva rotates refresh tokens, so two parallel refreshes would revoke each other.
fn refresh_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    &LOCK
}

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

fn random_base64url(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::fill(&mut bytes[..]);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// PKCE S256 challenge of a code verifier.
pub fn code_challenge(code_verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()))
}

pub fn is_canva_configured() -> bool {
    config::is_canva_configured()
}

pub fn is_canva_connected() -> bool {
    read_token().is_some()
}

/// Builds the authorize URL and remembers its state -> verifier pair for [`handle_redirect`].
pub fn build_authorize_url() -> String {
    let code_verifier = random_base64url(64);
    let state = random_base64url(32);
    let url = authorize_url(&code_challenge(&code_verifier), &state);
    if let Ok(mut pending) = pending_verifiers().lock() {
        pending.insert(state, code_verifier);
    }
    url
}

/// Authorize URL for a given PKCE challenge and state (same parameter order as the web app).
pub fn authorize_url(code_challenge: &str, state: &str) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "s256")
        .append_pair("scope", &config::CANVA_SCOPES.join(" "))
        .append_pair("response_type", "code")
        .append_pair("client_id", config::CANVA_CLIENT_ID)
        .append_pair("state", state)
        .append_pair("redirect_uri", config::REDIRECT_URI)
        .finish();
    format!("{}?{query}", config::CANVA_AUTHORIZE_URL)
}

/// Exchanges the authorization code of a redirect and saves the token.
pub async fn handle_redirect(code: &str, state: &str) -> anyhow::Result<()> {
    let code_verifier = pending_verifiers().lock().ok().and_then(|mut pending| pending.remove(state));
    let Some(code_verifier) = code_verifier else { anyhow::bail!(INVALID_STATE) };
    request_token(&[
        ("grant_type", "authorization_code"),
        ("code", code),
        ("code_verifier", &code_verifier),
        ("redirect_uri", config::REDIRECT_URI),
    ])
    .await?;
    Ok(())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn is_fresh(token: &StoredToken) -> bool {
    now_ms() < token.expires_at - 60_000
}

/// Returns a valid access token, refreshing it shortly before expiry. `force_refresh` is used after a
/// 401 (token revoked early, e.g. after the app's settings changed).
pub async fn get_access_token(force_refresh: bool) -> anyhow::Result<String> {
    let Some(token) = read_token() else { anyhow::bail!(NOT_CONNECTED) };
    if !force_refresh && is_fresh(&token) {
        return Ok(token.access_token);
    }
    let _guard = refresh_lock().lock().await;
    // Another task may have refreshed while this one waited for the lock.
    let Some(current) = read_token() else { anyhow::bail!(NOT_CONNECTED) };
    if current.access_token != token.access_token && is_fresh(&current) {
        return Ok(current.access_token);
    }
    request_token(&[("grant_type", "refresh_token"), ("refresh_token", &current.refresh_token)])
        .await
        .map(|t| t.access_token)
        .map_err(|_| anyhow!(SESSION_EXPIRED))
}

async fn request_token(params: &[(&str, &str)]) -> anyhow::Result<StoredToken> {
    let basic = STANDARD.encode(format!("{}:{}", config::CANVA_CLIENT_ID, config::CANVA_CLIENT_SECRET));
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(params).finish();
    let res = http()
        .post(format!("{}/oauth/token", config::CANVA_API_BASE))
        .header("Authorization", format!("Basic {basic}"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .context("Không gọi được Canva để cấp quyền")?;
    let status = res.status();
    let json: Value = res.json().await.unwrap_or_else(|_| Value::Object(Default::default()));
    let access_token = json.get("access_token").and_then(Value::as_str);
    let (true, Some(access_token)) = (status.is_success(), access_token) else {
        let reason = ["message", "error"]
            .iter()
            .find_map(|k| json.get(*k).filter(|v| !v.is_null()))
            .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
            .unwrap_or_else(|| "không rõ lý do".to_string());
        anyhow::bail!("Canva từ chối cấp quyền ({}): {reason}", status.as_u16());
    };
    let refresh_token = match json.get("refresh_token") {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => "undefined".to_string(),
    };
    let expires_in = json.get("expires_in").and_then(Value::as_f64).unwrap_or(3600.0);
    let token = StoredToken {
        access_token: access_token.to_string(),
        refresh_token,
        expires_at: now_ms() + (expires_in * 1000.0) as i64,
    };
    write_token(&token)?;
    Ok(token)
}

fn write_token(token: &StoredToken) -> anyhow::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let path = config::canva_token_file();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .with_context(|| format!("Không lưu được token Canva vào {}", path.display()))?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(serde_json::to_string(token)?.as_bytes())?;
    Ok(())
}

fn read_token() -> Option<StoredToken> {
    let text = std::fs::read_to_string(config::canva_token_file()).ok()?;
    serde_json::from_str(&text).ok()
}

/// Starts a Canva login: binds the loopback listener, then returns the authorize URL to open in the
/// browser and a task that completes once the redirect was handled (or after [`LOGIN_TIMEOUT`]).
pub async fn start_login() -> anyhow::Result<(String, tokio::task::JoinHandle<anyhow::Result<()>>)> {
    if !is_canva_configured() {
        anyhow::bail!("Thiếu CANVA_CLIENT_ID / CANVA_CLIENT_SECRET trong file .env. Xem docs/huong-dan-su-dung.md.");
    }
    let listener = TcpListener::bind((config::HOST, config::PORT)).await.with_context(|| {
        format!("Không mở được cổng {}:{} để nhận đăng nhập Canva (có thể app khác đang dùng cổng này).", config::HOST, config::PORT)
    })?;
    let url = build_authorize_url();
    let task = tokio::spawn(async move {
        match tokio::time::timeout(LOGIN_TIMEOUT, serve_redirect(listener)).await {
            Ok(result) => result,
            Err(_) => anyhow::bail!("Hết thời gian chờ đăng nhập Canva (5 phút). Hãy bấm \"Kết nối Canva\" lại."),
        }
    });
    Ok((url, task))
}

/// Accepts connections until one hits `/oauth/redirect`; other paths (e.g. favicon) get a 404.
async fn serve_redirect(listener: TcpListener) -> anyhow::Result<()> {
    loop {
        let (mut stream, _) = listener.accept().await.context("Lỗi khi nhận kết nối đăng nhập Canva")?;
        let Ok(target) = read_request_target(&mut stream).await else {
            let _ = respond(&mut stream, 400, "Yêu cầu không hợp lệ.").await;
            continue;
        };
        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        if path != "/oauth/redirect" {
            let _ = respond(&mut stream, 404, "Không tìm thấy.").await;
            continue;
        }
        let params: HashMap<String, String> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        let (code, state) = (params.get("code"), params.get("state"));
        let (None, Some(code), Some(state)) = (params.get("error"), code, state) else {
            let reason = params.get("error").cloned().unwrap_or_else(|| "thiếu mã xác thực".to_string());
            let message = format!("Canva không cấp quyền: {reason}.");
            let _ = respond(&mut stream, 400, &message).await;
            anyhow::bail!(message);
        };
        return match handle_redirect(code, state).await {
            Ok(()) => {
                let _ = respond(&mut stream, 200, "Đã kết nối Canva, quay lại app.").await;
                Ok(())
            }
            Err(error) => {
                let _ = respond(&mut stream, 500, &error.to_string()).await;
                Err(error)
            }
        };
    }
}

/// Reads the request head and returns the request target of a GET (e.g. `/oauth/redirect?code=..`).
async fn read_request_target(stream: &mut TcpStream) -> anyhow::Result<String> {
    let mut head = Vec::new();
    let mut buf = [0u8; 2048];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&buf[..n]);
        if head.len() > MAX_REQUEST_BYTES {
            anyhow::bail!("request head too large");
        }
    }
    parse_request_target(&String::from_utf8_lossy(&head)).ok_or_else(|| anyhow!("not a GET request"))
}

/// Request target of an HTTP/1.x GET request head.
pub fn parse_request_target(head: &str) -> Option<String> {
    let mut parts = head.lines().next()?.split_whitespace();
    let (Some("GET"), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else { return None };
    version.starts_with("HTTP/").then(|| target.to_string())
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

async fn respond(stream: &mut TcpStream, status: u16, message: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let body = format!(
        "<!doctype html><html lang=\"vi\"><head><meta charset=\"utf-8\"><title>Canva</title></head>\
         <body style=\"font-family:-apple-system,sans-serif;padding:48px;text-align:center\"><p>{}</p></body></html>",
        escape_html(message)
    );
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}
