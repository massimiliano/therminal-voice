//! Lettura delle impostazioni dal lato nativo.
//!
//! Finche la pipeline viveva nella webview, le impostazioni le leggeva React e le
//! passava a ogni chiamata. Ora che il percorso critico e in Rust, deve poterle
//! leggere da solo: il coordinatore non puo dipendere da una finestra che
//! potrebbe essere chiusa.

use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "settings.json";

#[derive(Clone, Debug)]
pub struct Config {
    pub api_key: String,
    pub whisper_model: String,
    pub rewrite_model: String,
    pub language: String,
    pub rewrite_enabled: bool,
    pub rewrite_prompt: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            whisper_model: "whisper-large-v3-turbo".to_string(),
            rewrite_model: "qwen/qwen3.6-27b".to_string(),
            language: "it".to_string(),
            rewrite_enabled: true,
            rewrite_prompt: String::new(),
        }
    }
}

fn read_string(store: &tauri_plugin_store::Store<tauri::Wry>, key: &str) -> Option<String> {
    match store.get(key) {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value),
        _ => None,
    }
}

fn read_bool(store: &tauri_plugin_store::Store<tauri::Wry>, key: &str) -> Option<bool> {
    match store.get(key) {
        Some(Value::Bool(value)) => Some(value),
        _ => None,
    }
}

pub fn load(app: &AppHandle) -> Config {
    let mut config = Config::default();

    let Ok(store) = app.store(STORE_FILE) else {
        return config;
    };

    if let Some(value) = read_string(&store, "apiKey") {
        config.api_key = value;
    }
    if let Some(value) = read_string(&store, "whisperModel") {
        config.whisper_model = value;
    }
    if let Some(value) = read_string(&store, "rewriteModel") {
        config.rewrite_model = value;
    }
    if let Some(value) = read_string(&store, "language") {
        config.language = value;
    }
    if let Some(value) = read_bool(&store, "rewriteEnabled") {
        config.rewrite_enabled = value;
    }
    if let Some(value) = read_string(&store, "rewritePrompt") {
        config.rewrite_prompt = value;
    }

    config
}
