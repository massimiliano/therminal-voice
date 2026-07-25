use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget};

static BUBBLE_STATE: OnceLock<Mutex<BubbleState>> = OnceLock::new();

fn bubble_state_store() -> &'static Mutex<BubbleState> {
    BUBBLE_STATE.get_or_init(|| Mutex::new(BubbleState::default()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BubbleState {
    pub phase: String,
    pub audio_level: f64,
    pub recording_ms: i64,
    /// Testo mostrato dentro la pill in caso di errore: una frase leggibile vale piu
    /// di un'icona rossa che non dice cosa e andato storto.
    #[serde(default)]
    pub message: String,
}

impl Default for BubbleState {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            audio_level: 0.0,
            recording_ms: 0,
            message: String::new(),
        }
    }
}

fn normalize_bubble_state(payload: BubbleState) -> BubbleState {
    let phase = if payload.phase.trim().is_empty() {
        "idle".to_string()
    } else {
        payload.phase.trim().to_string()
    };

    BubbleState {
        phase,
        audio_level: payload.audio_level.clamp(0.0, 1.0),
        recording_ms: payload.recording_ms.max(0),
        message: payload.message.trim().chars().take(80).collect(),
    }
}

#[tauri::command]
pub fn get_bubble_state() -> Result<BubbleState, String> {
    bubble_state_store()
        .lock()
        .map(|state| state.clone())
        .map_err(|_| "Bubble state lock poisoned".to_string())
}

#[tauri::command]
pub fn set_bubble_state(app: AppHandle, payload: BubbleState) -> Result<(), String> {
    let next_state = normalize_bubble_state(payload);

    {
        let mut state = bubble_state_store()
            .lock()
            .map_err(|_| "Bubble state lock poisoned".to_string())?;
        *state = next_state.clone();
    }

    app.emit_to(
        EventTarget::webview_window("bubble"),
        "bubble-state-changed",
        next_state,
    )
        .map_err(|error| error.to_string())
}
