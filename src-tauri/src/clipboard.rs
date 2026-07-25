use std::sync::{Mutex, OnceLock};
#[cfg(not(target_os = "macos"))]
use std::{thread, time::Duration};

use arboard::Clipboard;
#[cfg(not(target_os = "macos"))]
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

#[cfg(not(target_os = "macos"))]
fn simulate_key(event_type: EventType) -> Result<(), SimulateError> {
    simulate(&event_type)?;
    thread::sleep(Duration::from_millis(20));
    Ok(())
}

/// Su macOS l'incolla passa da `macos::paste`, che usa Command: qui resta il
/// percorso delle altre piattaforme.
#[cfg(not(target_os = "macos"))]
fn paste_modifier() -> Key {
    Key::ControlLeft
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
    // Su macOS l'incolla ha un percorso dedicato: salva ogni rappresentazione degli
    // appunti, marca il proprio contenuto come temporaneo e lo rimette a posto solo
    // se nel frattempo l'utente non ha copiato altro.
    //
    // La scrittura diretta via API di Accessibilita e stata provata e scartata: in
    // VS Code, Google Docs e Pages riesce senza inserire niente, e un fallimento che
    // non si puo intercettare fa sparire la dettatura senza lasciare traccia.
    #[cfg(target_os = "macos")]
    {
        if let Some(app_name) = crate::macos::text_insert::frontmost_application_name() {
            crate::logger::log_debug(format!("incolla verso {app_name}"));
        }

        return crate::macos::paste::paste_at_cursor(&text);
    }

    #[cfg(not(target_os = "macos"))]
    {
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
}

#[tauri::command]
pub fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    with_clipboard(|clipboard| clipboard.set_text(text.clone()).map_err(|error| error.to_string()))
}
