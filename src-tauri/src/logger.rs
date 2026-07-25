use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use tauri::{AppHandle, Manager};

static DEBUG_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static DEBUG_LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn debug_log_lock() -> &'static Mutex<()> {
    DEBUG_LOG_LOCK.get_or_init(|| Mutex::new(()))
}

fn timestamp_string() -> String {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => format!("{}.{:03}", duration.as_secs(), duration.subsec_millis()),
        Err(_) => "0.000".to_string(),
    }
}

fn resolve_log_path(app: &AppHandle) -> Result<PathBuf, String> {
    // Scrivere accanto all'eseguibile non è praticabile su macOS: quella cartella sta dentro
    // il bundle .app firmato, dove la scrittura fallisce o invalida la firma.
    #[cfg(not(target_os = "macos"))]
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            return Ok(parent.join("therminal-voice-debug.log"));
        }
    }

    let log_dir = app
        .path()
        .app_log_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|error| error.to_string())?;
    fs::create_dir_all(&log_dir).map_err(|error| error.to_string())?;
    Ok(log_dir.join("therminal-voice-debug.log"))
}

fn write_log_line(line: &str) -> Result<(), String> {
    let path = DEBUG_LOG_PATH
        .get()
        .ok_or_else(|| "Debug log path is not initialized".to_string())?;

    let _guard = debug_log_lock()
        .lock()
        .map_err(|_| "Debug log lock poisoned".to_string())?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;

    writeln!(file, "{line}").map_err(|error| error.to_string())
}

pub fn init_debug_log(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(path) = DEBUG_LOG_PATH.get() {
        return Ok(path.clone());
    }

    let path = resolve_log_path(app)?;
    let _ = DEBUG_LOG_PATH.set(path.clone());
    write_log_line(&format!("{} [backend] ===== app startup =====", timestamp_string()))?;
    Ok(path)
}

pub fn log_debug(message: impl AsRef<str>) {
    let _ = write_log_line(&format!(
        "{} [backend] {}",
        timestamp_string(),
        message.as_ref()
    ));
}

#[tauri::command]
pub fn append_debug_log(message: String) -> Result<(), String> {
    write_log_line(&format!("{} [frontend] {}", timestamp_string(), message))
}

#[tauri::command]
pub fn get_debug_log_path() -> Option<String> {
    DEBUG_LOG_PATH
        .get()
        .map(|path| path.to_string_lossy().to_string())
}
