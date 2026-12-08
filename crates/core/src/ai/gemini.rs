//! CONTRACT (implemented in phase 3). Gemini Interactions REST client.
use serde::de::DeserializeOwned;

/// One input part sent to Gemini.
#[derive(Debug, Clone)]
pub enum GeminiPart {
    Text(String),
    /// Raw image bytes (base64-encoded by the client) and their MIME type, e.g. "image/jpeg".
    Image { data: Vec<u8>, mime_type: String },
}

/// Sends one request and returns the JSON object matching `schema`, with the retry, fallback-model,
/// timeout and Vietnamese error behaviour of the former `gemini-client.ts`.
pub async fn generate_json<T: DeserializeOwned>(input: Vec<GeminiPart>, schema: serde_json::Value) -> anyhow::Result<T> {
    let _ = (input, schema);
    anyhow::bail!("Gemini client chưa được cài đặt")
}
