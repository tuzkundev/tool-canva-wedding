//! Gemini Interactions REST client (`POST v1beta/interactions`), port of the former `gemini-client.ts`.
//!
//! On top of the original retry/fallback behaviour, every request goes through an app-wide limiter:
//! at most [`MAX_CONCURRENT_REQUESTS`] calls are in flight at once (parallel orders share one free key),
//! and a 429 answer is waited out (Retry-After, else 20 s) up to [`MAX_QUOTA_WAITS`] times.
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::anyhow;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use crate::config;

/// One input part sent to Gemini.
#[derive(Debug, Clone)]
pub enum GeminiPart {
    Text(String),
    /// Raw image bytes (base64-encoded by the client) and their MIME type, e.g. "image/jpeg".
    Image { data: Vec<u8>, mime_type: String },
    /// A PDF file, sent inline like an image.
    Pdf(Vec<u8>),
}

pub const INTERACTIONS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
/// Photo classification with ~40 thumbnails can take a while; past this we treat the model as unavailable.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
const OVERLOAD_RETRY_DELAYS: [Duration; 1] = [Duration::from_secs(3)];
pub const MAX_CONCURRENT_REQUESTS: usize = 2;
pub const MAX_QUOTA_WAITS: u32 = 3;
const DEFAULT_QUOTA_WAIT_SECS: u64 = 20;

const QUOTA_MESSAGE: &str = "Gemini báo hết lượt gọi của gói miễn phí. Đợi khoảng một phút rồi thử lại, hoặc kiểm tra hạn mức trong Google AI Studio.";
const UNREADABLE_MESSAGE: &str = "Gemini trả về dữ liệu không đọc được. Hãy thử lại.";

fn limiter() -> &'static Semaphore {
    static LIMITER: Semaphore = Semaphore::const_new(MAX_CONCURRENT_REQUESTS);
    &LIMITER
}

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

pub fn is_gemini_configured() -> bool {
    config::is_gemini_configured()
}

/// JSON body of one Interactions request.
pub fn build_request_body(model: &str, input: &[GeminiPart], schema: &Value) -> Value {
    let input: Vec<Value> = input
        .iter()
        .map(|part| match part {
            GeminiPart::Text(text) => json!({ "type": "text", "text": text }),
            GeminiPart::Image { data, mime_type } => json!({ "type": "image", "data": STANDARD.encode(data), "mime_type": mime_type }),
            GeminiPart::Pdf(data) => json!({ "type": "document", "data": STANDARD.encode(data), "mime_type": "application/pdf" }),
        })
        .collect();
    json!({
        "model": model,
        "input": input,
        "response_format": { "type": "text", "mime_type": "application/json", "schema": schema },
    })
}

/// Text of the interaction's model output (`output_text` when present, else the concatenated model_output steps).
pub fn output_text(interaction: &Value) -> String {
    if let Some(text) = interaction.get("output_text").and_then(Value::as_str) {
        return text.to_string();
    }
    let Some(steps) = interaction.get("steps").and_then(Value::as_array) else { return String::new() };
    steps
        .iter()
        .filter(|step| step.get("type").and_then(Value::as_str) == Some("model_output"))
        .filter_map(|step| step.get("content").and_then(Value::as_array))
        .flatten()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect()
}

/// Parses the model's JSON text (empty text means `{}`) into `T`.
pub fn parse_output<T: DeserializeOwned>(text: &str) -> anyhow::Result<T> {
    let text = if text.trim().is_empty() { "{}" } else { text };
    serde_json::from_str(text).map_err(|_| anyhow!(UNREADABLE_MESSAGE))
}

#[derive(Debug)]
enum CallError {
    Timeout(String),
    Http { status: u16, message: String, retry_after: Option<u64> },
    Network(String),
}

impl CallError {
    fn message(&self) -> &str {
        match self {
            CallError::Timeout(m) | CallError::Network(m) | CallError::Http { message: m, .. } => m,
        }
    }

    fn is_quota(&self) -> bool {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"(?i)\b429\b|RESOURCE_EXHAUSTED|quota").expect("static regex"));
        matches!(self, CallError::Http { status: 429, .. }) || re.is_match(self.message())
    }

    fn is_overloaded(&self) -> bool {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"(?i)\b503\b|high demand|overloaded|UNAVAILABLE").expect("static regex"));
        matches!(self, CallError::Timeout(_) | CallError::Http { status: 503, .. }) || re.is_match(self.message())
    }
}

/// A wait for a Gemini turn, as reported to a [`WaitObserver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeminiWait {
    /// Waiting: `0` while every app-wide slot is busy, otherwise the rate-limit (429) back-off in seconds.
    Waiting(u64),
    /// The wait is over and the request is being sent.
    Resumed,
}

/// Receives the waits of every Gemini request made inside [`observe_waits`].
pub type WaitObserver = Arc<dyn Fn(GeminiWait) + Send + Sync>;

tokio::task_local! {
    static WAIT_OBSERVER: WaitObserver;
}

/// Runs `future`, reporting the waits of every Gemini request it makes (through the AI entry functions,
/// which call [`generate_json`]) to `observer`. Scopes nest: the innermost observer wins.
pub async fn observe_waits<F: Future>(observer: WaitObserver, future: F) -> F::Output {
    WAIT_OBSERVER.scope(observer, future).await
}

fn notify_scoped(event: GeminiWait) {
    let _ = WAIT_OBSERVER.try_with(|observer| observer(event));
}

/// Sends one request within the app-wide limiter, reporting a busy limiter as `Waiting(0)`.
async fn call_model(model: &str, body: &Value, on_event: &(impl Fn(GeminiWait) + Send + Sync)) -> Result<String, CallError> {
    let _permit = match limiter().try_acquire() {
        Ok(permit) => permit,
        Err(_) => {
            on_event(GeminiWait::Waiting(0));
            let permit = limiter().acquire().await.map_err(|e| CallError::Network(e.to_string()))?;
            on_event(GeminiWait::Resumed);
            permit
        }
    };
    let request = async {
        let res = http()
            .post(INTERACTIONS_URL)
            .header("content-type", "application/json")
            .header("x-goog-api-key", config::GEMINI_API_KEY)
            .json(body)
            .send()
            .await
            .map_err(|e| CallError::Network(e.to_string()))?;
        let status = res.status();
        let retry_after = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let text = res.text().await.map_err(|e| CallError::Network(e.to_string()))?;
        if !status.is_success() {
            return Err(CallError::Http { status: status.as_u16(), message: format!("{} {}", status.as_u16(), text.trim()), retry_after });
        }
        let interaction: Value = serde_json::from_str(&text).map_err(|e| CallError::Network(format!("phản hồi không phải JSON: {e}")))?;
        Ok(output_text(&interaction))
    };
    match tokio::time::timeout(REQUEST_TIMEOUT, request).await {
        Ok(result) => result,
        Err(_) => Err(CallError::Timeout(format!("{model} không trả lời sau {}s", REQUEST_TIMEOUT.as_secs()))),
    }
}

/// Sends one request and returns the JSON object matching `schema`, with the retry, fallback-model,
/// timeout and Vietnamese error behaviour of the former `gemini-client.ts`.
/// Waits are reported to the observer of the enclosing [`observe_waits`] scope, if any.
pub async fn generate_json<T: DeserializeOwned>(input: Vec<GeminiPart>, schema: serde_json::Value) -> anyhow::Result<T> {
    generate(input, schema, notify_scoped).await
}

/// Like [`generate_json`], reporting every wait for a Gemini turn through `on_wait(seconds)`:
/// `0` while all app-wide slots are busy, otherwise the rate-limit (429) back-off about to be slept.
pub async fn generate_json_observed<T: DeserializeOwned>(
    input: Vec<GeminiPart>,
    schema: serde_json::Value,
    on_wait: impl Fn(u64) + Send + Sync,
) -> anyhow::Result<T> {
    generate(input, schema, move |event| {
        if let GeminiWait::Waiting(seconds) = event {
            on_wait(seconds);
        }
    })
    .await
}

async fn generate<T: DeserializeOwned>(input: Vec<GeminiPart>, schema: Value, on_event: impl Fn(GeminiWait) + Send + Sync) -> anyhow::Result<T> {
    if !is_gemini_configured() {
        anyhow::bail!("Chưa có GEMINI_API_KEY trong file .env.");
    }
    let mut models: Vec<&str> = Vec::new();
    for model in [config::GEMINI_MODEL, config::GEMINI_FALLBACK_MODEL] {
        if !model.is_empty() && !models.contains(&model) {
            models.push(model);
        }
    }
    let mut last_error = String::new();
    let mut quota_waits = 0;
    for model in &models {
        let body = build_request_body(model, &input, &schema);
        let mut attempt = 0;
        while attempt <= OVERLOAD_RETRY_DELAYS.len() {
            let error = match call_model(model, &body, &on_event).await {
                Ok(text) => return parse_output(&text),
                Err(error) => error,
            };
            last_error = error.message().to_string();
            if error.is_quota() {
                if quota_waits >= MAX_QUOTA_WAITS {
                    anyhow::bail!(QUOTA_MESSAGE);
                }
                quota_waits += 1;
                let seconds = match &error {
                    CallError::Http { retry_after: Some(s), .. } => *s,
                    _ => DEFAULT_QUOTA_WAIT_SECS,
                };
                on_event(GeminiWait::Waiting(seconds));
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                on_event(GeminiWait::Resumed);
                continue; // a rate-limit wait does not count as an overload attempt
            }
            if !error.is_overloaded() {
                anyhow::bail!("Gemini lỗi: {}", error.message());
            }
            if matches!(error, CallError::Timeout(_)) {
                break; // a slow model will not get faster on retry; try the next one
            }
            if let Some(delay) = OVERLOAD_RETRY_DELAYS.get(attempt) {
                tokio::time::sleep(*delay).await;
            }
            attempt += 1;
        }
    }
    let detail: String = last_error.chars().take(200).collect();
    anyhow::bail!("Gemini đang quá tải ({}). Đợi vài phút rồi bấm lại. Chi tiết: {detail}", models.join(", "))
}
