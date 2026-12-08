//! Canva MCP client (Streamable HTTP, JSON-RPC); one session per order so parallel orders never share state.
//! Uses the same OAuth token as the REST APIs; the app must have "Canva MCP" turned on in the Developer Portal.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::anyhow;
use serde_json::{Map, Value, json};

use super::oauth::get_access_token;

pub const MCP_URL: &str = "https://api.canva.com/connect/v1/mcp";
const PROTOCOL_VERSION: &str = "2025-06-18";

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

enum PostError {
    /// The server forgot our session (404 with a session id): the caller re-initialises.
    SessionExpired,
    Other(anyhow::Error),
}

impl From<anyhow::Error> for PostError {
    fn from(error: anyhow::Error) -> Self {
        PostError::Other(error)
    }
}

impl From<PostError> for anyhow::Error {
    fn from(error: PostError) -> Self {
        match error {
            PostError::SessionExpired => anyhow!("Phiên Canva MCP đã hết hạn."),
            PostError::Other(error) => error,
        }
    }
}

#[derive(Debug, Default)]
pub struct McpSession {
    session_id: tokio::sync::Mutex<Option<String>>,
    next_id: AtomicU64,
}

impl McpSession {
    pub fn new() -> Self { Self::default() }

    fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Posts one JSON-RPC message. Returns the parsed reply and the session id announced by the server.
    async fn post(&self, body: &Value, session_id: Option<&str>) -> Result<(Value, Option<String>), PostError> {
        let mut refreshed = false;
        loop {
            let token = get_access_token(refreshed).await?;
            let mut request = http()
                .post(MCP_URL)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json, text/event-stream")
                .header("Authorization", format!("Bearer {token}"))
                .json(body);
            if let Some(id) = session_id {
                request = request.header("Mcp-Session-Id", id);
            }
            let res = request.send().await.map_err(|e| anyhow!("Không gọi được Canva MCP: {e}"))?;
            let announced = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_string);
            let status = res.status().as_u16();
            if status == 401 && !refreshed {
                refreshed = true;
                continue;
            }
            let text = res.text().await.map_err(|e| anyhow!("Không đọc được phản hồi Canva MCP: {e}"))?;
            if status == 404 && (announced.is_some() || session_id.is_some()) {
                return Err(PostError::SessionExpired);
            }
            if !(200..300).contains(&status) {
                if status == 500 {
                    return Err(anyhow!("Canva MCP lỗi máy chủ. Kiểm tra app đã bật \"Canva MCP\" và đã bấm \"Kết nối lại\" Canva chưa.").into());
                }
                let snippet: String = text.chars().take(200).collect();
                return Err(anyhow!("Canva MCP lỗi {status}: {snippet}").into());
            }
            return Ok((parse_rpc_body(&text)?, announced));
        }
    }

    /// Returns the session id, opening a session first when there is none.
    async fn ensure_session(&self) -> anyhow::Result<Option<String>> {
        let mut session = self.session_id.lock().await;
        if session.is_some() {
            return Ok(session.clone());
        }
        let init = json!({
            "jsonrpc": "2.0",
            "id": self.next_id(),
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "tool-canva-wedding", "version": env!("CARGO_PKG_VERSION") },
            },
        });
        let (reply, announced) = self.post(&init, None).await?;
        if let Some(error) = reply.get("error") {
            anyhow::bail!("Không mở được phiên Canva MCP: {}", error_message(error));
        }
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
        let (_, again) = self.post(&initialized, announced.as_deref()).await?;
        *session = again.or(announced);
        Ok(session.clone())
    }

    /// Sends one JSON-RPC request within the session, re-opening the session once if it expired.
    async fn send(&self, method: &str, params: &Value) -> anyhow::Result<Value> {
        let mut retried = false;
        loop {
            let session_id = self.ensure_session().await?;
            let body = json!({ "jsonrpc": "2.0", "id": self.next_id(), "method": method, "params": params });
            match self.post(&body, session_id.as_deref()).await {
                Ok((response, announced)) => {
                    if announced.is_some() {
                        *self.session_id.lock().await = announced;
                    }
                    return Ok(response);
                }
                Err(PostError::SessionExpired) => {
                    *self.session_id.lock().await = None;
                    if retried {
                        return Err(PostError::SessionExpired.into());
                    }
                    retried = true;
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Text parts of a tool result, one string per content item.
    async fn call_tool_raw(&self, name: &str, args: &Value) -> anyhow::Result<Vec<String>> {
        let response = self.send("tools/call", &json!({ "name": name, "arguments": args })).await?;
        if let Some(error) = response.get("error") {
            anyhow::bail!("Canva MCP ({name}): {}", error_message(error));
        }
        let result = response.get("result");
        let parts: Vec<String> = result
            .and_then(|r| r.get("content"))
            .and_then(Value::as_array)
            .map(|content| {
                content
                    .iter()
                    .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
                    .map(|c| c.get("text").and_then(Value::as_str).unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();
        if result.and_then(|r| r.get("isError")).is_some_and(is_truthy) {
            let joined: String = parts.join(" ").chars().take(300).collect();
            anyhow::bail!("Canva MCP ({name}): {joined}");
        }
        Ok(parts)
    }

    /// Calls a tool and parses its JSON result. `user_intent` is required by every Canva tool.
    pub async fn call_tool(&self, name: &str, args: Value, user_intent: &str) -> anyhow::Result<Value> {
        let parts = self.call_tool_raw(name, &with_user_intent(args, user_intent)).await?;
        serde_json::from_str(&parts.concat()).map_err(|e| anyhow!("Canva MCP ({name}) trả về dữ liệu không đọc được: {e}"))
    }

    /// Like call_tool, for tools returning one JSON object per content item (e.g. get-assets).
    pub async fn call_tool_list(&self, name: &str, args: Value, user_intent: &str) -> anyhow::Result<Vec<Value>> {
        let parts = self.call_tool_raw(name, &with_user_intent(args, user_intent)).await?;
        let mut values = Vec::new();
        for part in &parts {
            values.extend(parse_concatenated_json(part).map_err(|e| anyhow!("Canva MCP ({name}) trả về dữ liệu không đọc được: {e}"))?);
        }
        Ok(values)
    }

    /// Sends any JSON-RPC request (e.g. `tools/list`) within this session and returns its `result`.
    pub async fn request(&self, method: &str, params: Value) -> anyhow::Result<Value> {
        let response = self.send(method, &params).await?;
        if let Some(error) = response.get("error") {
            anyhow::bail!("Canva MCP ({method}): {}", error_message(error));
        }
        Ok(response.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn with_user_intent(args: Value, user_intent: &str) -> Value {
    let mut map = match args {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    map.insert("user_intent".to_string(), Value::String(user_intent.to_string()));
    Value::Object(map)
}

fn error_message(error: &Value) -> String {
    match error.get("message") {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => "undefined".to_string(),
    }
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Parses an MCP HTTP reply: empty -> `{}`, an SSE stream -> its first `data:` line, else plain JSON.
pub fn parse_rpc_body(text: &str) -> anyhow::Result<Value> {
    if text.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let payload = text.split('\n').find_map(|line| line.strip_prefix("data:")).unwrap_or(text);
    serde_json::from_str(payload).map_err(|e| anyhow!("Canva MCP trả về dữ liệu không đọc được: {e}"))
}

/// Parses text holding one or more JSON values back to back ("{...}{...}").
pub fn parse_concatenated_json(text: &str) -> anyhow::Result<Vec<Value>> {
    let bytes = text.as_bytes();
    let mut values = Vec::new();
    let mut depth: i64 = 0;
    let mut start = 0;
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if ch == b'\\' {
                i += 1;
            } else if ch == b'"' {
                in_string = false;
            }
        } else if ch == b'"' {
            in_string = true;
        } else if ch == b'{' || ch == b'[' {
            if depth == 0 {
                start = i;
            }
            depth += 1;
        } else if ch == b'}' || ch == b']' {
            depth -= 1;
            if depth == 0 {
                values.push(serde_json::from_str(&text[start..=i])?);
            }
        }
        i += 1;
    }
    Ok(values)
}
