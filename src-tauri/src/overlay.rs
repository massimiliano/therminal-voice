//! La pill: un NSPanel non attivante che sta sopra tutto.
//!
//! La versione precedente prendeva una NSWindow normale e le regolava a mano
//! livello, comportamento di collezione, opacita e ombra. Non poteva funzionare
//! del tutto: una NSWindow **non puo** essere non attivante, quel comportamento
//! appartiene a NSPanel con `nonactivatingPanel`. Da li venivano la pill che non
//! si vedeva, quella che rubava il fuoco e quella che spariva sotto le app a
//! schermo intero, tre sintomi dello stesso errore di partenza.
//!
//! La finestra e piu grande della pill e resta di dimensione fissa: la pill si
//! espande e si contrae dentro, via CSS. Ridimensionare la finestra a ogni
//! cambio di stato costa un riposizionamento del window server, e si vede.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::logger::log_debug;

pub const WINDOW_LABEL: &str = "pill";
pub const STATE_EVENT: &str = "pill-state";

/// La finestra ospite. Piu larga della pill perche questa possa crescere senza
/// che la finestra si muova.
const WINDOW_WIDTH: f64 = 420.0;
const WINDOW_HEIGHT: f64 = 132.0;

/// Distanza dal bordo inferiore dello schermo utile.
const BOTTOM_MARGIN: f64 = 12.0;

/// Se la finestra risulti gia ordinata davanti. Evita di riordinarla a ogni
/// fotogramma del livello audio.
static SHOWN: AtomicU64 = AtomicU64::new(0);

/// L'utente ha chiesto di non vederla. E l'unico motivo per cui la pill sparisce:
/// la fase non c'entra piu.
///
/// A riposo la pill resta a schermo, minima e attenuata. Tenerla nascosta
/// sembrava discreto, ma toglie l'unica cosa che l'utente puo guardare per
/// sapere se l'app e viva: senza, l'unico modo di scoprirlo e premere fn e
/// sperare. Wispr Flow tiene la sua barra sempre presente proprio per questo,
/// e la descrive come qualcosa che "segnala disponibilita senza rumore".
static USER_HIDDEN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
tauri_nspanel::tauri_panel! {
    panel!(PillPanel {
        config: {
            // Non deve mai diventare la finestra chiave: l'utente sta scrivendo
            // in un'altra app, e la dettatura non ha senso se le rubiamo il fuoco.
            can_become_key_window: false,
            is_floating_panel: true
        }
    })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PillState {
    pub phase: &'static str,
    pub level: f64,
    pub elapsed_ms: u64,
    pub message: String,
}

/// Posizione in basso al centro dello schermo che contiene il cursore.
#[cfg(target_os = "macos")]
fn bottom_center(app: &AppHandle) -> Option<(f64, f64)> {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|position| app.monitor_from_point(position.x, position.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;

    // Area utile e non schermo intero: sotto ci sta il Dock, e una pill che gli
    // si appoggia sopra copre le icone proprio mentre l'utente sta lavorando.
    //
    // Le misure arrivano in pixel fisici mentre la posizione della finestra si
    // esprime in punti logici. Su uno schermo Retina la differenza e un fattore
    // due, ed e il motivo per cui la pill finiva fuori dallo schermo: esisteva,
    // cambiava stato, e non la vedeva nessuno.
    let scale = monitor.scale_factor();
    let work_area = monitor.work_area();
    let size = work_area.size.to_logical::<f64>(scale);
    let position = work_area.position.to_logical::<f64>(scale);

    Some((
        position.x + (size.width - WINDOW_WIDTH) / 2.0,
        position.y + size.height - WINDOW_HEIGHT - BOTTOM_MARGIN,
    ))
}

#[cfg(target_os = "macos")]
pub fn create(app: &AppHandle) -> Result<(), String> {
    use tauri::WebviewUrl;
    use tauri_nspanel::{CollectionBehavior, PanelBuilder, PanelLevel, StyleMask};

    if app.get_webview_window(WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let (x, y) = bottom_center(app).unwrap_or((100.0, 100.0));

    PanelBuilder::<_, PillPanel>::new(app, WINDOW_LABEL)
        .url(WebviewUrl::App("pill.html".into()))
        .title("Therminal Voice")
        .position(tauri::Position::Logical(tauri::LogicalPosition { x, y }))
        .size(tauri::Size::Logical(tauri::LogicalSize {
            width: WINDOW_WIDTH,
            height: WINDOW_HEIGHT,
        }))
        // Livello status: sopra le finestre normali e sopra il Dock.
        .level(PanelLevel::Status)
        .has_shadow(false)
        .transparent(true)
        .no_activate(true)
        .corner_radius(0.0)
        .style_mask(StyleMask::empty().borderless().nonactivating_panel())
        // Senza `full_screen_auxiliary` la pill sparisce quando l'utente e in
        // un'app a schermo intero, che e proprio quando serve.
        .collection_behavior(
            CollectionBehavior::new()
                .can_join_all_spaces()
                .full_screen_auxiliary()
                .stationary()
                .ignores_cycle(),
        )
        // La pill non intercetta il mouse. E la risposta al difetto piu citato di
        // Wispr Flow: la sua barra copre il pulsante Invia di Gmail e i controlli
        // delle videochiamate, ed e nata una utility di terze parti solo per
        // spostarla. Qui i click passano attraverso.
        .ignores_mouse_events(true)
        .with_window(|window| {
            window
                .decorations(false)
                .transparent(true)
                .focusable(false)
                // Senza questo macOS sospende la webview della pill dopo circa
                // sette secondi che e nascosta: i timer si fermano, le animazioni
                // si congelano, e alla comparsa successiva si vede lo stato
                // vecchio. E il motivo tecnico per cui il percorso critico non
                // puo vivere in una finestra nascosta, e qui serve comunque
                // perche la pill sta nascosta quasi tutto il tempo.
                .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        })
        .build()
        .map_err(|error| format!("pannello della pill non creato: {error}"))?;

    log_debug("pill creata come NSPanel non attivante");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn create(_app: &AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn set_visible(app: &AppHandle, visible: bool) {
    use tauri_nspanel::ManagerExt;

    let visible = visible && !USER_HIDDEN.load(Ordering::SeqCst);
    let was_visible = SHOWN.swap(u64::from(visible), Ordering::SeqCst) == 1;
    if was_visible == visible {
        return;
    }

    let app = app.clone();
    // AppKit si tocca solo dal thread principale. Chiamato da un thread
    // qualsiasi non da errore e non ha effetto: la finestra risulta mostrata e
    // resta invisibile, che e il guasto piu difficile da diagnosticare di tutti.
    let _ = app.clone().run_on_main_thread(move || {
        let Ok(panel) = app.get_webview_panel(WINDOW_LABEL) else {
            log_debug("pill: pannello non trovato");
            return;
        };

        if visible {
            // Riposiziona a ogni comparsa: l'utente puo aver cambiato schermo o
            // risoluzione da quando la pill e stata creata.
            if let Some((x, y)) = bottom_center(&app) {
                if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
                    let _ = window.set_position(tauri::Position::Logical(
                        tauri::LogicalPosition { x, y },
                    ));
                }
            }
            // `order_front_regardless` invece di `make_key_and_order_front`:
            // mette la finestra davanti senza attivare l'app, che e esattamente
            // quello che serve mentre l'utente sta scrivendo altrove.
            panel.order_front_regardless();
        } else {
            panel.hide();
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn set_visible(_app: &AppHandle, _visible: bool) {}

fn publish(app: &AppHandle, state: PillState, visible: bool) {
    set_visible(app, visible);
    // Mirato sulla finestra della pill, non in broadcast: un emit globale ha
    // gia mostrato di non raggiungere in modo affidabile tutte le webview, e
    // mandare trenta stati al secondo a chiunque ascolti e spreco puro.
    let _ = app.emit_to(tauri::EventTarget::webview_window(WINDOW_LABEL), STATE_EVENT, state);
}

/// A riposo, con l'indicazione se l'app sia davvero pronta a dettare.
///
/// La differenza fra "pronta" e "non pronta" e la ragione per cui la pill resta
/// a schermo. Un permesso revocato o una chiave mancante prima si scoprivano
/// solo premendo fn e non ottenendo niente, che dall'esterno e indistinguibile
/// da un guasto.
pub fn publish_idle(app: &AppHandle, ready: bool) {
    publish(
        app,
        PillState {
            phase: if ready { "idle" } else { "notReady" },
            level: 0.0,
            elapsed_ms: 0,
            message: String::new(),
        },
        true,
    );
}

/// Nasconde o rimostra la pill su richiesta dell'utente.
///
/// Un indicatore sempre a schermo e utile finche non da fastidio. La critica
/// piu ricorrente a Wispr Flow e proprio che la sua barra copre il pulsante
/// Invia di Gmail e i controlli delle videochiamate, quindi la via d'uscita
/// deve esserci ed essere a un clic.
pub fn set_user_hidden(app: &AppHandle, hidden: bool) {
    USER_HIDDEN.store(hidden, Ordering::SeqCst);
    // Forza il prossimo confronto: lo stato desiderato e cambiato sotto i piedi.
    SHOWN.store(u64::from(hidden), Ordering::SeqCst);
    set_visible(app, !hidden);
}

pub fn is_user_hidden() -> bool {
    USER_HIDDEN.load(Ordering::SeqCst)
}

pub fn publish_recording(app: &AppHandle, elapsed_ms: u64) {
    #[cfg(target_os = "macos")]
    let level = crate::macos::audio::get_audio_level();
    #[cfg(not(target_os = "macos"))]
    let level = 0.0;

    publish(
        app,
        PillState {
            phase: "recording",
            level,
            elapsed_ms,
            message: String::new(),
        },
        true,
    );
}

pub fn publish_working(app: &AppHandle) {
    publish(
        app,
        PillState {
            phase: "working",
            level: 0.0,
            elapsed_ms: 0,
            message: String::new(),
        },
        true,
    );
}

pub fn publish_done(app: &AppHandle) {
    publish(
        app,
        PillState {
            phase: "done",
            level: 0.0,
            elapsed_ms: 0,
            message: String::new(),
        },
        true,
    );
}

pub fn publish_error(app: &AppHandle, message: &str) {
    publish(
        app,
        PillState {
            phase: "error",
            level: 0.0,
            elapsed_ms: 0,
            message: message.to_string(),
        },
        true,
    );
}
