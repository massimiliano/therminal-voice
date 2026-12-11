use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

static HISTORY_DB_PATH: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub text: String,
    pub favorite: bool,
    pub created_at: i64,
    pub word_count: i64,
    pub recording_ms: i64,
    pub rewrite_ms: i64,
    pub transcription_ms: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveHistoryEntryPayload {
    pub text: String,
    pub word_count: i64,
    pub recording_ms: i64,
    pub rewrite_ms: i64,
    pub transcription_ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageStats {
    pub sessions: i64,
    pub total_recording_ms: i64,
    pub total_words: i64,
    pub total_rewrite_ms: i64,
    pub total_transcription_ms: i64,
    pub reset_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateHistoryFavoritePayload {
    pub id: i64,
    pub favorite: bool,
}

fn current_timestamp_ms() -> Result<i64, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_millis() as i64)
}

fn resolve_db_path(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app.path().app_data_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&path).map_err(|error| error.to_string())?;

    let legacy_path = path.join("voicepaste-history.db");
    let current_path = path.join("therminal-voice-history.db");

    if !current_path.exists() && legacy_path.exists() {
        fs::rename(&legacy_path, &current_path).map_err(|error| error.to_string())?;
    }

    Ok(current_path)
}

fn map_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        text: row.get(1)?,
        favorite: row.get::<_, i64>(2)? == 1,
        created_at: row.get(3)?,
        word_count: row.get(4)?,
        recording_ms: row.get(5)?,
        rewrite_ms: row.get(6)?,
        transcription_ms: row.get(7)?,
    })
}

fn open_connection() -> Result<Connection, String> {
    let path = HISTORY_DB_PATH
        .get()
        .ok_or_else(|| "History database is not initialized.".to_string())?;

    Connection::open(path).map_err(|error| error.to_string())
}

fn emit_history_updated(app: &AppHandle) {
    let _ = app.emit("history-updated", ());
    let _ = app.emit("stats-updated", ());
}

fn fetch_entry_by_id(connection: &Connection, id: i64) -> Result<HistoryEntry, String> {
    connection
        .query_row(
            "SELECT id, text, favorite, created_at, word_count, recording_ms, rewrite_ms, transcription_ms
             FROM history_entries
             WHERE id = ?1",
            params![id],
            map_entry,
        )
        .map_err(|error| error.to_string())
}

fn column_exists(connection: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let query = format!("PRAGMA table_info({table})");
    let mut statement = connection.prepare(&query).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| error.to_string())?;

    for column_name in rows {
        if column_name.map_err(|error| error.to_string())? == column {
            return Ok(true);
        }
    }

    Ok(false)
}

fn ensure_schema(connection: &Connection) -> Result<(), String> {
    if !column_exists(connection, "history_entries", "transcription_ms")? {
        connection
            .execute(
                "ALTER TABLE history_entries ADD COLUMN transcription_ms INTEGER NOT NULL DEFAULT 0",
                [],
            )
            .map_err(|error| error.to_string())?;
    }

    connection
        .execute(
            "
            CREATE TABLE IF NOT EXISTS usage_stats_meta (
              id INTEGER PRIMARY KEY CHECK (id = 1),
              reset_at INTEGER NOT NULL DEFAULT 0
            );
            ",
            [],
        )
        .map_err(|error| error.to_string())?;

    connection
        .execute(
            "INSERT OR IGNORE INTO usage_stats_meta (id, reset_at) VALUES (1, 0)",
            [],
        )
        .map_err(|error| error.to_string())?;

    Ok(())
}

fn get_stats_reset_at(connection: &Connection) -> Result<i64, String> {
    connection
        .query_row(
            "SELECT reset_at FROM usage_stats_meta WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}

pub fn init_history_database(app: &AppHandle) -> Result<(), String> {
    let path = resolve_db_path(app)?;

    if HISTORY_DB_PATH.get().is_none() {
        let _ = HISTORY_DB_PATH.set(path.clone());
    }

    let connection = Connection::open(Path::new(&path)).map_err(|error| error.to_string())?;
    connection
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS history_entries (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              text TEXT NOT NULL,
              favorite INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL,
              word_count INTEGER NOT NULL DEFAULT 0,
              recording_ms INTEGER NOT NULL DEFAULT 0,
              rewrite_ms INTEGER NOT NULL DEFAULT 0,
              transcription_ms INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_history_entries_created_at
            ON history_entries(created_at DESC);

            CREATE INDEX IF NOT EXISTS idx_history_entries_favorite
            ON history_entries(favorite DESC, created_at DESC);
            ",
        )
        .map_err(|error| error.to_string())?;

    ensure_schema(&connection)
}

#[tauri::command]
pub fn list_history_entries() -> Result<Vec<HistoryEntry>, String> {
    let connection = open_connection()?;
    let mut statement = connection
        .prepare(
            "SELECT id, text, favorite, created_at, word_count, recording_ms, rewrite_ms, transcription_ms
             FROM history_entries
             ORDER BY favorite DESC, created_at DESC",
        )
        .map_err(|error| error.to_string())?;

    let rows = statement
        .query_map([], map_entry)
        .map_err(|error| error.to_string())?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

/// I testi piu recenti, per cercarci i nomi che l'utente usa davvero.
///
/// Tutto resta sul computer: i testi vengono letti, contati e dimenticati.
pub fn recent_texts(limit: usize) -> Vec<String> {
    let Ok(connection) = open_connection() else {
        return Vec::new();
    };

    let Ok(mut statement) = connection
        .prepare("SELECT text FROM history_entries ORDER BY created_at DESC LIMIT ?1")
    else {
        return Vec::new();
    };

    statement
        .query_map(params![limit as i64], |row| row.get::<_, String>(0))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// L'ultima dettatura riuscita, se esiste.
///
/// Serve al ripescaggio: capita di dettare con il cursore nel posto sbagliato, e
/// il testo finisce da qualche parte che non era quella voluta. Senza un modo di
/// riaverlo l'unica strada e aprire le impostazioni e cercarlo a mano, che e
/// molta strada per rimediare a mezzo secondo di disattenzione.
pub fn last_text() -> Option<String> {
    let connection = open_connection().ok()?;

    connection
        .query_row(
            "SELECT text FROM history_entries ORDER BY created_at DESC LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .filter(|testo| !testo.trim().is_empty())
}

/// Registra una dettatura riuscita dal lato nativo.
///
/// Il percorso della dettatura non passa piu dalla webview, quindi non puo
/// nemmeno passare dal comando che la webview usava per scrivere la cronologia.
/// Un errore qui non deve costare la dettatura: il testo e gia stato inserito,
/// e perderne la traccia e molto meno grave che far vedere un errore.
pub fn record(app: &AppHandle, text: &str, recording_ms: u64, transcription_ms: u64) {
    let word_count = text.split_whitespace().count() as i64;

    let result = save_history_entry(
        app.clone(),
        SaveHistoryEntryPayload {
            text: text.to_string(),
            word_count,
            recording_ms: recording_ms as i64,
            rewrite_ms: 0,
            transcription_ms: transcription_ms as i64,
        },
    );

    if let Err(error) = result {
        crate::logger::log_debug(format!("cronologia non salvata: {error}"));
    }
}

#[tauri::command]
pub fn save_history_entry(
    app: AppHandle,
    payload: SaveHistoryEntryPayload,
) -> Result<HistoryEntry, String> {
    let connection = open_connection()?;
    let timestamp = current_timestamp_ms()?;

    connection
        .execute(
            "INSERT INTO history_entries (text, favorite, created_at, word_count, recording_ms, rewrite_ms, transcription_ms)
             VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6)",
            params![
                payload.text.trim(),
                timestamp,
                payload.word_count,
                payload.recording_ms,
                payload.rewrite_ms,
                payload.transcription_ms
            ],
        )
        .map_err(|error| error.to_string())?;

    let entry = fetch_entry_by_id(&connection, connection.last_insert_rowid())?;
    emit_history_updated(&app);
    Ok(entry)
}

#[tauri::command]
pub fn update_history_favorite(
    app: AppHandle,
    payload: UpdateHistoryFavoritePayload,
) -> Result<(), String> {
    let connection = open_connection()?;
    connection
        .execute(
            "UPDATE history_entries SET favorite = ?1 WHERE id = ?2",
            params![if payload.favorite { 1 } else { 0 }, payload.id],
        )
        .map_err(|error| error.to_string())?;
    emit_history_updated(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_history_entry(app: AppHandle, id: i64) -> Result<(), String> {
    let connection = open_connection()?;
    connection
        .execute("DELETE FROM history_entries WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    emit_history_updated(&app);
    Ok(())
}

#[tauri::command]
pub fn clear_history_entries(app: AppHandle) -> Result<(), String> {
    let connection = open_connection()?;
    connection
        .execute("DELETE FROM history_entries", [])
        .map_err(|error| error.to_string())?;
    emit_history_updated(&app);
    Ok(())
}

#[tauri::command]
pub fn get_usage_stats() -> Result<UsageStats, String> {
    let connection = open_connection()?;
    let reset_at = get_stats_reset_at(&connection)?;

    connection
        .query_row(
            "
            SELECT
              COUNT(*),
              COALESCE(SUM(recording_ms), 0),
              COALESCE(SUM(word_count), 0),
              COALESCE(SUM(rewrite_ms), 0),
              COALESCE(SUM(transcription_ms), 0)
            FROM history_entries
            WHERE created_at > ?1
            ",
            params![reset_at],
            |row| {
                Ok(UsageStats {
                    sessions: row.get(0)?,
                    total_recording_ms: row.get(1)?,
                    total_words: row.get(2)?,
                    total_rewrite_ms: row.get(3)?,
                    total_transcription_ms: row.get(4)?,
                    reset_at,
                })
            },
        )
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn reset_usage_stats(app: AppHandle) -> Result<(), String> {
    let connection = open_connection()?;
    let timestamp = current_timestamp_ms()?;

    connection
        .execute(
            "UPDATE usage_stats_meta SET reset_at = ?1 WHERE id = 1",
            params![timestamp],
        )
        .map_err(|error| error.to_string())?;

    let _ = app.emit("stats-updated", ());
    Ok(())
}
