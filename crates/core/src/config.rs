//! App configuration. Secrets are compiled in by `build.rs` from the repo-root `.env`.
use std::path::PathBuf;
use std::sync::OnceLock;

macro_rules! build_env {
    ($key:literal, $default:expr) => {
        match option_env!(concat!("WEDDING_", $key)) {
            Some(v) => v,
            None => $default,
        }
    };
}

pub const PORT: u16 = 3210;
pub const HOST: &str = "127.0.0.1";
pub const REDIRECT_URI: &str = "http://127.0.0.1:3210/oauth/redirect";

pub const CANVA_CLIENT_ID: &str = build_env!("CANVA_CLIENT_ID", "");
pub const CANVA_CLIENT_SECRET: &str = build_env!("CANVA_CLIENT_SECRET", "");
/// profile:read is listed by the Canva MCP server (used by the no-label editing mode).
pub const CANVA_SCOPES: &[&str] = &["design:content:read", "design:content:write", "design:meta:read", "asset:read", "asset:write", "profile:read"];
pub const CANVA_API_BASE: &str = "https://api.canva.com/rest/v1";
pub const CANVA_AUTHORIZE_URL: &str = "https://www.canva.com/api/oauth/authorize";

pub const GEMINI_API_KEY: &str = build_env!("GEMINI_API_KEY", "");
/// Fast and reliable on the free tier; the fallback is used when the main model is overloaded or too slow.
pub const GEMINI_MODEL: &str = build_env!("GEMINI_MODEL", "gemini-3.5-flash-lite");
pub const GEMINI_FALLBACK_MODEL: &str = build_env!("GEMINI_FALLBACK_MODEL", "gemini-4-hydrogen");

/// Google Cloud API key with Drive API enabled; the Gemini key works too if Drive API is enabled in its project.
pub fn drive_api_key() -> &'static str {
    let own = build_env!("GOOGLE_DRIVE_API_KEY", "");
    if own.is_empty() { GEMINI_API_KEY } else { own }
}

/// Approved template maps are shared through this Workers KV namespace (created with wrangler).
pub const CLOUDFLARE_ACCOUNT_ID: &str = build_env!("CLOUDFLARE_ACCOUNT_ID", "c79a7244bfc9de6a8c5219d9ac2ce157");
pub const CLOUDFLARE_KV_NAMESPACE_ID: &str = build_env!("CLOUDFLARE_KV_NAMESPACE_ID", "6aeed12d02724e36818c00022e3eb230");
/// API token limited to "Workers KV Storage: Edit". Empty means template maps stay on this machine only.
pub const CLOUDFLARE_KV_TOKEN: &str = build_env!("CLOUDFLARE_KV_TOKEN", "");

pub fn is_canva_configured() -> bool { !CANVA_CLIENT_ID.is_empty() && !CANVA_CLIENT_SECRET.is_empty() }
pub fn is_gemini_configured() -> bool { !GEMINI_API_KEY.is_empty() }
pub fn is_kv_configured() -> bool { !CLOUDFLARE_KV_TOKEN.is_empty() }

/// ~/Library/Application Support/CanvaWedding (override with WEDDING_DATA_DIR for tests).
pub fn data_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::var_os("WEDDING_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
            let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            home.join("Library/Application Support/CanvaWedding")
        });
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
}
pub fn orders_dir() -> PathBuf { data_dir().join("orders") }
pub fn templates_dir() -> PathBuf { data_dir().join("templates") }
pub fn canva_token_file() -> PathBuf { data_dir().join("canva-token.json") }
