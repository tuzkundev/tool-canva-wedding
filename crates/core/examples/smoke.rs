//! Live smoke checks of the network clients:
//! `cargo run -p wedding_core --example smoke -- gemini|canva|kv`
use serde_json::{Value, json};
use wedding_core::ai::gemini::{self, GeminiPart};
use wedding_core::canva::{mcp::McpSession, oauth};
use wedding_core::templates::kv_store;

async fn smoke_gemini() -> anyhow::Result<()> {
    let schema = json!({
        "type": "object",
        "properties": { "greeting": { "type": "string" }, "number": { "type": "integer" } },
        "required": ["greeting", "number"],
    });
    let input = vec![GeminiPart::Text("Trả về lời chào ngắn bằng tiếng Việt và số 42.".to_string())];
    let result: Value = gemini::generate_json_observed(input, schema, |seconds| eprintln!("đang chờ lượt Gemini ({seconds}s)")).await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

async fn smoke_canva() -> anyhow::Result<()> {
    let connected = oauth::is_canva_connected();
    println!("canva configured: {}, connected: {connected}", oauth::is_canva_configured());
    if !connected {
        return Ok(());
    }
    let session = McpSession::new();
    let tools = session.request("tools/list", json!({})).await?;
    let names: Vec<&str> = tools
        .get("tools")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|t| t.get("name").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    println!("MCP tools ({}): {}", names.len(), names.join(", "));
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("gemini") => smoke_gemini().await,
        Some("canva") => smoke_canva().await,
        Some("kv") => {
            println!("kv enabled: {}", kv_store::is_enabled());
            Ok(())
        }
        Some("card") => {
            // Reads a photographed paper invitation: smoke card <image>...
            let paths: Vec<std::path::PathBuf> = std::env::args().skip(2).map(Into::into).collect();
            for item in wedding_core::orders::workflow::read_card(&paths).await? {
                println!("{}: {}", item.label, item.value);
            }
            Ok(())
        }
        Some("pdf") => {
            // Reads a PDF form: smoke pdf <file.pdf>
            let path = std::path::PathBuf::from(std::env::args().nth(2).unwrap_or_default());
            println!("{}", wedding_core::forms::pdf_form::read_pdf_form(&path).await?);
            Ok(())
        }
        _ => anyhow::bail!("usage: smoke gemini|canva|kv|card <images>|pdf <file>"),
    }
}
