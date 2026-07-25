use std::{
    sync::{Mutex, OnceLock},
    thread,
    time::Duration,
};

use arboard::Clipboard;
use rdev::{simulate, EventType, Key, SimulateError};

fn clipboard_snapshot() -> &'static Mutex<Option<String>> {
    static CLIPBOARD_SNAPSHOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    CLIPBOARD_SNAPSHOT.get_or_init(|| Mutex::new(None))
}

fn with_clipboard<F>(mut action: F) -> Result<(), String>
where
    F: FnMut(&mut Clipboard) -> Result<(), String>,
{
    let mut clipboard = Clipboard::new().map_err(|error| error.to_string())?;
    action(&mut clipboard)
}

fn simulate_key(event_type: EventType) -> Result<(), SimulateError> {
    simulate(&event_type)?;
    thread::sleep(Duration::from_millis(20));
    Ok(())
}

/// Il modificatore dell'incolla cambia sistema: Command su macOS, Control altrove.
fn paste_modifier() -> Key {
    if cfg!(target_os = "macos") {
        Key::MetaLeft
    } else {
        Key::ControlLeft
    }
}

fn restore_clipboard_inner() -> Result<(), String> {
    let saved = clipboard_snapshot()
        .lock()
        .map_err(|_| "Clipboard lock poisoned".to_string())?
        .clone();

    with_clipboard(|clipboard| match &saved {
        Some(text) => clipboard
            .set_text(text.clone())
            .map_err(|error| error.to_string()),
        None => clipboard.clear().map_err(|error| error.to_string()),
    })
}

#[tauri::command]
pub fn save_clipboard() -> Result<(), String> {
    let text = Clipboard::new()
        .ok()
        .and_then(|mut clipboard| clipboard.get_text().ok());

    *clipboard_snapshot()
        .lock()
        .map_err(|_| "Clipboard lock poisoned".to_string())? = text;

    Ok(())
}

#[tauri::command]
pub fn restore_clipboard() -> Result<(), String> {
    restore_clipboard_inner()
}

#[tauri::command]
pub fn set_and_paste(text: String) -> Result<(), String> {
    // Su macOS si prova prima la scrittura diretta nel campo a fuoco: non tocca gli
    // appunti dell'utente e non dipende da una simulazione di tasti. Dove non e
    // possibile, si torna all'incolla classico senza che l'utente se ne accorga.
    #[cfg(target_os = "macos")]
    if crate::macos::text_insert::insert_into_focused_element(&text) {
        return Ok(());
    }

    with_clipboard(|clipboard| {
        clipboard
            .set_text(text.clone())
            .map_err(|error| error.to_string())
    })?;
    thread::sleep(Duration::from_millis(50));

    let modifier = paste_modifier();

    simulate_key(EventType::KeyPress(modifier)).map_err(|error| error.to_string())?;
    simulate_key(EventType::KeyPress(Key::KeyV)).map_err(|error| error.to_string())?;
    simulate_key(EventType::KeyRelease(Key::KeyV)).map_err(|error| error.to_string())?;
    simulate_key(EventType::KeyRelease(modifier)).map_err(|error| error.to_string())?;

    thread::spawn(|| {
        thread::sleep(Duration::from_millis(500));
        let _ = restore_clipboard_inner();
    });

    Ok(())
}

#[tauri::command]
pub fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    with_clipboard(|clipboard| clipboard.set_text(text.clone()).map_err(|error| error.to_string()))
}
