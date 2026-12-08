//! Injects secrets from the repo-root `.env` at build time, so the shipped app needs no config file.
//! A variable already set in the build environment wins over `.env`. Nothing here is written to git.
use std::{env, fs, path::Path};

const KEYS: &[&str] = &[
    "CANVA_CLIENT_ID",
    "CANVA_CLIENT_SECRET",
    "GEMINI_API_KEY",
    "GEMINI_MODEL",
    "GEMINI_FALLBACK_MODEL",
    "GOOGLE_DRIVE_API_KEY",
    "CLOUDFLARE_ACCOUNT_ID",
    "CLOUDFLARE_KV_NAMESPACE_ID",
    "CLOUDFLARE_KV_TOKEN",
];

fn main() {
    let env_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env");
    println!("cargo:rerun-if-changed={}", env_file.display());
    let from_file = fs::read_to_string(&env_file).unwrap_or_default();
    for key in KEYS {
        println!("cargo:rerun-if-env-changed={key}");
        let value = env::var(key).ok().filter(|v| !v.is_empty()).or_else(|| {
            from_file.lines().find_map(|line| {
                let (k, v) = line.trim().split_once('=')?;
                (k.trim() == *key).then(|| v.trim().trim_matches('"').to_string())
            })
        });
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            println!("cargo:rustc-env=WEDDING_{key}={v}");
        }
    }
}
