mod config;
mod coordinator;
mod failure;
mod groq;
mod history;
mod keyterms;
mod logger;
mod overlay;
mod pending;
mod resample;
mod scribe;
#[cfg(target_os = "macos")]
mod macos;

use std::sync::OnceLock;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

use crate::history::{
    clear_history_entries, delete_history_entry, get_usage_stats, init_history_database,
    list_history_entries, reset_usage_stats, save_history_entry, update_history_favorite,
};
use crate::logger::{append_debug_log, get_debug_log_path, init_debug_log, log_debug};

pub(crate) fn show_settings_window(app: &AppHandle) {
    if let Some(settings) = app.get_webview_window("settings") {
        if settings.is_minimized().unwrap_or(false) {
            let _ = settings.unminimize();
        }

        let _ = settings.show();
        let _ = settings.set_focus();
    }
}

/// La prima riga del menu della barra: dice se l'app puo dettare.
///
/// E il posto in cui si guarda quando qualcosa non va. La pill lo dice con un
/// pallino, che pero non spiega; la finestra lo spiega, ma va aperta. Il menu
/// sta in mezzo: un clic, e si legge.
static TRAY_STATUS: OnceLock<MenuItem<Wry>> = OnceLock::new();

pub fn set_tray_status(ready: bool) {
    if let Some(item) = TRAY_STATUS.get() {
        let _ = item.set_text(if ready {
            "Pronta: tieni premuto fn e parla"
        } else {
            "Serve un intervento: apri la finestra"
        });
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    // Non si puo scegliere: e una riga da leggere, non un comando.
    let status_item = MenuItem::with_id(app, "status", "Avvio…", false, None::<&str>)?;
    let _ = TRAY_STATUS.set(status_item.clone());

    let settings_item = MenuItem::with_id(
        app,
        "settings",
        "Cronologia e impostazioni…",
        true,
        None::<&str>,
    )?;
    // La pill sta sempre a schermo per dire che l'app e viva, ma un indicatore
    // fisso e utile finche non da fastidio: la critica piu ricorrente a Wispr
    // Flow e che la sua barra copre il pulsante Invia di Gmail. La via d'uscita
    // deve essere a un clic.
    let pill_item = CheckMenuItem::with_id(
        app,
        "toggle-pill",
        "Mostra la pill",
        true,
        true,
        None::<&str>,
    )?;
    // La scorciatoia esiste, ma una scorciatoia che non si vede da nessuna parte
    // non esiste per chi non la conosce: chi ha scritto l'app se la ricorda, chi
    // la usa no. Wispr Flow tiene la stessa voce nel menu per questo motivo.
    let paste_item = MenuItem::with_id(
        app,
        "paste-last",
        "Incolla l'ultima dettatura  ⌃⌘V",
        true,
        None::<&str>,
    )?;
    let quit_item =
        MenuItem::with_id(app, "quit", "Esci da Therminal Voice", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &PredefinedMenuItem::separator(app)?,
            &paste_item,
            &pill_item,
            &PredefinedMenuItem::separator(app)?,
            &settings_item,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "settings" => show_settings_window(app),
            "toggle-pill" => {
                let nascosta = !crate::overlay::is_user_hidden();
                crate::overlay::set_user_hidden(app, nascosta);
                log_debug(format!(
                    "pill {} dall'utente",
                    if nascosta { "nascosta" } else { "rimostrata" }
                ));
            }
            "paste-last" => {
                // Passa dal coordinatore come tutto il resto, cosi si mette in
                // fila con le dettature invece di incrociarsi con una in corso.
                crate::coordinator::send(crate::coordinator::Command::PasteLast);
            }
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

/// Stato del gesto per la schermata dei permessi.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GestureStatus {
    running: bool,
    receiving: bool,
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn gesture_status() -> GestureStatus {
    GestureStatus {
        running: crate::macos::gesture::is_running(),
        receiving: crate::macos::gesture::is_receiving(),
    }
}

/// Riaggancia l'ascolto dei tasti senza riavviare l'app.
///
/// Serve dopo che l'utente concede l'accessibilita: il permesso non e retroattivo
/// sui tap gia falliti, e senza questo l'unico rimedio sarebbe riavviare.
#[cfg(target_os = "macos")]
#[tauri::command]
fn retry_gesture(app: AppHandle) -> GestureStatus {
    if let Err(error) = crate::macos::gesture::start(&app) {
        log_debug(format!("gesto non riavviato: {error}"));
    }

    gesture_status()
}

/// Prova la chiave ElevenLabs aprendo una sessione di dettatura vera.
///
/// Sta in Rust e non nella webview perche la prova giusta e la connessione in
/// tempo reale, che la webview non sa fare con l'intestazione della chiave.
#[tauri::command]
async fn test_scribe_connection(api_key: String) -> Result<(), String> {
    crate::scribe::test_connection(&api_key).await
}

/// Propone i nomi propri piu frequenti nella cronologia, esclusi quelli che
/// sono gia nella lista dei termini.
#[tauri::command]
fn suggest_keyterms(existing: String) -> Vec<crate::keyterms::Suggestion> {
    let known = crate::config::parse_keyterms(&existing);
    let texts = crate::history::recent_texts(5000);

    crate::keyterms::suggest(&texts, &known, 12)
}

/// La pagina della pill ha finito di caricarsi e chiede lo stato corrente:
/// quello pubblicato prima che fosse pronta ad ascoltare è andato perso.
#[tauri::command]
fn pill_ready(app: AppHandle) {
    overlay::resend(&app);
}

/// Il tasto del mouse è sceso sulla pill. Se sia un clic o l'inizio di un
/// trascinamento lo decide il lato nativo, che vede il rilascio.
#[tauri::command]
fn pill_pressed(app: AppHandle) {
    overlay::pressed(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launched_from_autostart = std::env::args().any(|arg| arg == "--autostart");

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_settings_window(app);
        }))
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_notification::init());

    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }

    builder
        .invoke_handler(tauri::generate_handler![
            append_debug_log,
            get_debug_log_path,
            quit_app,
            test_scribe_connection,
            suggest_keyterms,
            pill_ready,
            pill_pressed,
            #[cfg(target_os = "macos")]
            crate::macos::paste::copy_text_to_clipboard,
            #[cfg(target_os = "macos")]
            crate::macos::audio::current_microphone,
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
            gesture_status,
            #[cfg(target_os = "macos")]
            retry_gesture,
        ])
        .setup(move |app| {
            let log_path = init_debug_log(app.handle())?;
            log_debug(format!("===== avvio, log in {} =====", log_path.display()));

            init_history_database(app.handle())?;

            if let Some(settings) = app.get_webview_window("settings") {
                if launched_from_autostart {
                    log_debug("avvio automatico: la finestra impostazioni resta nascosta");
                } else {
                    let _ = settings.show();
                    let _ = settings.set_focus();
                }
            }

            // La pill nasce all'avvio e non viene mai distrutta: creare una
            // webview al momento della dettatura costerebbe un ritardo visibile
            // proprio nell'istante in cui l'utente si aspetta una risposta.
            if let Err(error) = overlay::create(app.handle()) {
                log_debug(format!("pill non creata: {error}"));
            }

            // La pill si trascina, e dove la lascia l'utente ci deve restare
            // anche dopo un riavvio. Quello che si sposta è la finestra, ma
            // quello che l'utente vuole ritrovare al suo posto è la testina
            // della pill: perciò si ricorda il suo centro, non l'angolo della
            // finestra.
            #[cfg(target_os = "macos")]
            if let Some(pill) = app.get_webview_window(overlay::WINDOW_LABEL) {
                pill.on_window_event(move |event| {
                    if !matches!(event, tauri::WindowEvent::Moved(_)) {
                        return;
                    }

                    if !overlay::move_is_from_user() {
                        return;
                    }

                    // Mentre la mano la sposta si annota e basta. I conti (dove
                    // è finita la testina, da che parte srotolare il nastro)
                    // si fanno una volta, quando il tasto viene rilasciato.
                    overlay::note_user_move();
                });
            }

            #[cfg(target_os = "macos")]
            {
                use crate::macos::permissions::{self, PermissionState};

                let permissions = permissions::snapshot();
                log_debug(format!(
                    "permessi: accessibilita={:?} monitoraggio_input={:?} microfono={:?}",
                    permissions.accessibility,
                    permissions.input_monitoring,
                    permissions.microphone
                ));

                if !launched_from_autostart {
                    // Servono entrambi e l'utente li confonde: il monitoraggio
                    // input fa arrivare i tasti, l'accessibilita permette di
                    // incollare. Chiederne uno solo lascia l'app a meta, in un
                    // modo che sembra un guasto invece che un permesso mancante.
                    if permissions.input_monitoring != PermissionState::Granted {
                        permissions::request_input_monitoring();
                    }

                    if permissions.accessibility != PermissionState::Granted {
                        permissions::request_accessibility();
                    }
                }
            }

            // Il coordinatore prima del gesto: quando il primo evento arriva,
            // deve trovare qualcuno che lo ascolta.
            coordinator::start(app.handle().clone());

            #[cfg(target_os = "macos")]
            if let Err(error) = crate::macos::gesture::start(app.handle()) {
                log_debug(format!("gesto non avviato: {error}"));
            }

            build_tray(app.handle())?;

            // Primo fotogramma: la pill compare gia dicendo se e pronta, invece
            // di restare invisibile finche non si preme fn. Era quello il punto
            // cieco: senza indicatore, "l'app e viva" e "l'app e morta" hanno
            // esattamente lo stesso aspetto.
            let ready = coordinator::is_ready(app.handle());
            overlay::publish_idle(app.handle(), ready);
            set_tray_status(ready);

            log_debug("avvio completato");

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("errore durante l'esecuzione dell'applicazione");
}
