//! CONTRACT (implemented in phase 3). Canva MCP client; one session per order so parallel orders never share state.
use serde_json::Value;

#[derive(Debug, Default)]
pub struct McpSession {
    session_id: tokio::sync::Mutex<Option<String>>,
}

impl McpSession {
    pub fn new() -> Self { Self::default() }

    /// Calls a tool and parses its JSON result. `user_intent` is required by every Canva tool.
    pub async fn call_tool(&self, name: &str, args: Value, user_intent: &str) -> anyhow::Result<Value> {
        let _ = (&self.session_id, name, args, user_intent);
        anyhow::bail!("Canva MCP chưa được cài đặt")
    }

    /// Like call_tool, for tools returning one JSON object per content item (e.g. get-assets).
    pub async fn call_tool_list(&self, name: &str, args: Value, user_intent: &str) -> anyhow::Result<Vec<Value>> {
        let _ = (name, args, user_intent);
        anyhow::bail!("Canva MCP chưa được cài đặt")
    }
}
