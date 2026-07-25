mod bubble;
mod clipboard;
mod history;
mod keyboard;
mod logger;
#[cfg(target_os = "macos")]
mod macos;

use std::sync::Arc;

use keyboard::{
    attach_shortcut_handler, fallback_shortcuts, register_shortcut_listener, register_shortcuts,
    shortcuts_from_strings, ShortcutRegistration,
};
use serde_json::Value;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_store::StoreExt;

use crate::bubble::{get_bubble_state, set_bubble_state};
use crate::clipboard::{copy_text_to_clipboard, restore_clipboard, save_clipboard, set_and_paste};
use crate::history::{
    clear_history_entries, delete_history_entry, get_usage_stats, init_history_database,
    list_history_entries, reset_usage_stats, save_history_entry, update_history_favorite,
};
use crate::logger::{append_debug_log, get_debug_log_path, init_debug_log, log_debug};

fn show_settings_window(app: &AppHandle) {
    log_debug("show_settings_window called");
    if let Some(settings) = app.get_webview_window("settings") {
        if settings.is_minimized().unwrap_or(false) {
            let _ = settings.unminimize();
        }

        let _ = settings.show();
        let _ = settings.set_focus();
    }
}

struct LoadedShortcuts {
    start: String,
    stop: String,
}

/// Su Mac il gesto naturale e fn tenuto premuto, come nelle app di dettatura di sistema.
/// Altrove fn non e intercettabile e si resta sulla combinazione classica.
fn default_shortcut_string() -> &'static str {
    if cfg!(target_os = "macos") {
        "Fn"
    } else {
        "Ctrl+Shift+R"
    }
}

fn load_shortcuts(app: &AppHandle) -> LoadedShortcuts {
    let store = app.store("settings.json").ok();
    let legacy_shortcut = store
        .as_ref()
        .and_then(|store| store.get("shortcut"))
        .and_then(|value| match value {
            Value::String(shortcut) => Some(shortcut),
            _ => None,
        });
    let start_shortcut = store
        .as_ref()
        .and_then(|store| store.get("startShortcut"))
        .and_then(|value| match value {
            Value::String(shortcut) => Some(shortcut),
            _ => None,
        })
        .or_else(|| legacy_shortcut.clone())
        .unwrap_or_else(|| default_shortcut_string().to_string());
    let stop_shortcut = store
        .as_ref()
        .and_then(|store| store.get("stopShortcut"))
        .and_then(|value| match value {
            Value::String(shortcut) => Some(shortcut),
            _ => None,
        })
        .or_else(|| legacy_shortcut.clone())
        .unwrap_or_else(|| start_shortcut.clone());

    log_debug(format!(
        "loaded shortcuts from store: start={} stop={}",
        start_shortcut, stop_shortcut
    ));

    LoadedShortcuts {
        start: start_shortcut,
        stop: stop_shortcut,
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "settings" => show_settings_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_settings_window(&tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Alza la pill sopra ogni finestra, comprese le app a schermo intero.
/// Va chiamata dal frontend appena la finestra della pill esiste.
#[cfg(target_os = "macos")]
#[tauri::command]
fn pin_bubble_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bubble")
        .ok_or_else(|| "finestra della pill non trovata".to_string())?;

    // Come sopra: AppKit vuole il thread principale, altrimenti l'operazione riesce
    // sulla carta e non cambia nulla sullo schermo.
    app.run_on_main_thread(move || {
        let _ = crate::macos::window_level::pin_above_everything(&window);
    })
    .map_err(|error| error.to_string())
}

/// Mostra o nasconde la pill dal lato nativo.
///
/// Passare da qui invece che da `show()`/`hide()` di Tauri e necessario: una finestra
/// senza decorazioni che non deve rubare il fuoco va ordinata esplicitamente nello
/// stack del window server, altrimenti risulta visibile all'applicazione e invisibile
/// all'utente.
#[cfg(target_os = "macos")]
#[tauri::command]
fn set_bubble_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("bubble")
        .ok_or_else(|| "finestra della pill non trovata".to_string())?;

    // Le finestre di AppKit si toccano solo dal thread principale. Chiamate da un
    // thread qualsiasi, come quello su cui girano i comandi, non danno errore e non
    // hanno effetto: la finestra risulta mostrata e resta invisibile.
    app.run_on_main_thread(move || {
        if visible {
            // Servono entrambi: `show` aggiorna lo stato che Tauri tiene per la
            // finestra, l'ordinamento nativo la mette davanti davvero.
            let _ = window.show();
            let _ = crate::macos::window_level::pin_above_everything(&window);
            let _ = crate::macos::window_level::order_front_without_focus(&window);
        } else {
            let _ = crate::macos::window_level::order_out(&window);
            let _ = window.hide();
        }
    })
    .map_err(|error| error.to_string())
}

/// Riaggancia l'ascolto dei tasti globali senza riavviare l'app.
/// Da chiamare quando l'utente ha appena concesso l'accessibilita.
#[cfg(target_os = "macos")]
#[tauri::command]
fn retry_key_listener(
    app: AppHandle,
    registration: tauri::State<'_, Arc<ShortcutRegistration>>,
) -> bool {
    keyboard::retry_modifier_listener(&app, registration.inner().clone());
    crate::macos::event_tap::is_running()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launched_from_autostart = std::env::args().any(|arg| arg == "--autostart");
    let shortcut_registration = Arc::new(ShortcutRegistration::default());
    let shortcut_handler_registration = shortcut_registration.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_settings_window(app);
        }))
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    attach_shortcut_handler(app, shortcut_handler_registration.clone(), shortcut, event.state());
                })
                .build(),
        )
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            get_bubble_state,
            set_bubble_state,
            copy_text_to_clipboard,
            save_clipboard,
            restore_clipboard,
            set_and_paste,
            append_debug_log,
            get_debug_log_path,
            quit_app,
            list_history_entries,
            get_usage_stats,
            reset_usage_stats,
            save_history_entry,
            update_history_favorite,
            delete_history_entry,
            clear_history_entries,
            #[cfg(target_os = "macos")]
            crate::macos::permissions::get_permissions,
            #[cfg(target_os = "macos")]
            crate::macos::permissions::request_accessibility_permission,
            #[cfg(target_os = "macos")]
            crate::macos::permissions::request_input_monitoring_permission,
            #[cfg(target_os = "macos")]
            crate::macos::permissions::request_microphone_permission,
            #[cfg(target_os = "macos")]
            crate::macos::permissions::open_privacy_settings,
            #[cfg(target_os = "macos")]
            retry_key_listener,
            #[cfg(target_os = "macos")]
            pin_bubble_window,
            #[cfg(target_os = "macos")]
            set_bubble_visible,
            #[cfg(target_os = "macos")]
            crate::macos::audio::start_audio_capture,
            #[cfg(target_os = "macos")]
            crate::macos::audio::stop_audio_capture,
            #[cfg(target_os = "macos")]
            crate::macos::audio::get_audio_level
        ])
        .setup(move |app| {
            app.manage(shortcut_registration.clone());
            let log_path = init_debug_log(app.handle())?;
            log_debug(format!("debug log path: {}", log_path.display()));
            log_debug("setup started");

            if let Some(settings) = app.get_webview_window("settings") {
                if launched_from_autostart {
                    log_debug("launched from autostart; settings window remains hidden");
                } else {
                    let _ = settings.show();
                    let _ = settings.set_focus();
                    log_debug("settings window shown during setup");
                }
            }
            init_history_database(app.handle())?;
            log_debug("history database initialized");

            #[cfg(target_os = "macos")]
            {
                use crate::macos::permissions::{self, PermissionState};

                let permissions = permissions::snapshot();
                log_debug(format!(
                    "permessi macOS: accessibilita={:?} monitoraggio_input={:?} microfono={:?}",
                    permissions.accessibility,
                    permissions.input_monitoring,
                    permissions.microphone
                ));

                if !launched_from_autostart {
                    // Servono entrambi e l'utente li confonde: il monitoraggio input fa
                    // arrivare i tasti, l'accessibilita permette di incollare il testo.
                    // Chiederne uno solo lascia l'app a meta, in un modo che sembra
                    // un guasto invece che un permesso mancante.
                    if permissions.input_monitoring != PermissionState::Granted {
                        log_debug("monitoraggio input mancante: mostro il dialogo di sistema");
                        permissions::request_input_monitoring();
                    }

                    if permissions.accessibility != PermissionState::Granted {
                        log_debug("accessibilita mancante: mostro il dialogo di sistema");
                        permissions::request_accessibility();
                    }
                }
            }

            let shortcuts = load_shortcuts(app.handle());
            let shortcut_bindings = shortcuts_from_strings(&shortcuts.start, &shortcuts.stop);
            if let Err(error) = register_shortcuts(
                app.handle(),
                shortcut_registration.clone(),
                shortcut_bindings,
            ) {
                eprintln!("shortcut registration failed during startup: {error}");
                log_debug(format!("shortcut registration failed during startup: {error}"));
                let _ = register_shortcuts(
                    app.handle(),
                    shortcut_registration.clone(),
                    fallback_shortcuts(),
                );
                log_debug("fallback shortcut registration attempted");
            }
            register_shortcut_listener(app.handle(), shortcut_registration.clone());
            log_debug("shortcut listener registered");
            build_tray(app.handle())?;
            log_debug("tray built successfully");

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
