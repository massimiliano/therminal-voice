//! La pill: un NSPanel non attivante che sta sopra tutto.
//!
//! La versione precedente prendeva una NSWindow normale e le regolava a mano
//! livello, comportamento di collezione, opacita e ombra. Non poteva funzionare
//! del tutto: una NSWindow **non puo** essere non attivante, quel comportamento
//! appartiene a NSPanel con `nonactivatingPanel`. Da li venivano la pill che non
//! si vedeva, quella che rubava il fuoco e quella che spariva sotto le app a
//! schermo intero, tre sintomi dello stesso errore di partenza.
//!
//! La finestra si stringe attorno alla pill, una misura per fase. Non e una
//! finezza estetica: da quando la pill si puo trascinare, la finestra intercetta
//! il mouse, e ogni punto in cui e piu grande del contenuto e un punto dello
//! schermo dove i click dell'utente spariscono senza motivo.
//!
//! Crescendo la finestra si allarga subito e poi il contenuto la riempie con
//! calma. Rimpicciolendo si aspetta che l'animazione finisca, altrimenti la pill
//! verrebbe tagliata mentre si ritira.

use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::logger::log_debug;

pub const WINDOW_LABEL: &str = "pill";
pub const STATE_EVENT: &str = "pill-state";

/// Chiave con cui si ricorda dove l'utente ha messo la pill.
const ANCHOR_KEY: &str = "pillAnchor";
const STORE_FILE: &str = "settings.json";

/// Misura della finestra per ogni fase, in punti logici. Comprende il margine
/// che serve all'animazione del contenuto per non toccare i bordi.
fn window_size(phase: &str) -> (f64, f64) {
    match phase {
        "recording" => (208.0, 52.0),
        "working" => (152.0, 52.0),
        "done" => (132.0, 52.0),
        "error" => (380.0, 56.0),
        // idle e notReady: la pill a riposo e poco piu di un pallino.
        _ => (96.0, 44.0),
    }
}

/// Deve coprire la transizione piu lunga del CSS, che e 190 ms.
const SHRINK_DELAY: Duration = Duration::from_millis(230);

/// Distanza dal bordo inferiore dello schermo utile, quando la posizione non e
/// mai stata scelta dall'utente.
const BOTTOM_MARGIN: f64 = 12.0;

/// Ultima fase per cui geometria e visibilita sono state applicate.
///
/// Durante la dettatura lo stato viene pubblicato trenta volte al secondo per il
/// livello audio, ma la fase cambia poche volte: solo li serve toccare la
/// finestra. Il valore 0 significa "mai applicata".
static LAST_APPLIED_PHASE: AtomicU64 = AtomicU64::new(0);

fn phase_id(phase: &str) -> u64 {
    match phase {
        "idle" => 1,
        "notReady" => 2,
        "recording" => 3,
        "working" => 4,
        "done" => 5,
        "error" => 6,
        _ => 7,
    }
}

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

/// Area utile dello schermo sotto il cursore, in punti logici.
///
/// Utile e non intera: sotto c'e il Dock, e una pill che gli si appoggia sopra
/// copre le icone proprio mentre l'utente sta lavorando. Le misure dei monitor
/// arrivano in pixel fisici mentre la posizione delle finestre si esprime in
/// punti logici: su uno schermo Retina la differenza e un fattore due, ed e il
/// motivo per cui la pill una volta finiva fuori dallo schermo.
#[cfg(target_os = "macos")]
fn work_area(app: &AppHandle) -> Option<(f64, f64, f64, f64)> {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|position| app.monitor_from_point(position.x, position.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;

    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let size = area.size.to_logical::<f64>(scale);
    let position = area.position.to_logical::<f64>(scale);

    Some((position.x, position.y, size.width, size.height))
}

/// Dove sta il centro della pill quando l'utente non l'ha mai spostata.
#[cfg(target_os = "macos")]
fn default_anchor(app: &AppHandle) -> (f64, f64) {
    let Some((x, y, larghezza, altezza)) = work_area(app) else {
        return (400.0, 400.0);
    };

    let (_, alt_finestra) = window_size("idle");
    (x + larghezza / 2.0, y + altezza - BOTTOM_MARGIN - alt_finestra / 2.0)
}

/// Riporta dentro lo schermo un punto che ci e finito fuori.
///
/// Succede staccando un monitor o cambiando risoluzione. Una pill fuori
/// dall'area visibile e indistinguibile da un'app che non parte, ed e gia
/// successo una volta in questo progetto.
#[cfg(target_os = "macos")]
fn clamp_anchor(app: &AppHandle, anchor: (f64, f64)) -> (f64, f64) {
    let Some((x, y, larghezza, altezza)) = work_area(app) else {
        return anchor;
    };

    // Il margine tiene la pill sempre afferrabile con il mouse.
    let bordo = 24.0;
    (
        anchor.0.clamp(x + bordo, x + larghezza - bordo),
        anchor.1.clamp(y + bordo, y + altezza - bordo),
    )
}

#[cfg(target_os = "macos")]
fn load_anchor(app: &AppHandle) -> (f64, f64) {
    use tauri_plugin_store::StoreExt;

    let salvato = app.store(STORE_FILE).ok().and_then(|store| {
        let valore = store.get(ANCHOR_KEY)?;
        let x = valore.get("x")?.as_f64()?;
        let y = valore.get("y")?.as_f64()?;
        Some((x, y))
    });

    let grezzo = salvato.unwrap_or_else(|| default_anchor(app));
    let corretto = clamp_anchor(app, grezzo);

    // Se il valore salvato era fuori dallo schermo lo si riscrive corretto, una
    // volta sola. Senza, un centro finito fuori resterebbe li per sempre: a ogni
    // comparsa verrebbe riportato al bordo, e da fuori sembrerebbe che la pill
    // rifiuti di restare dove l'hai messa. E' esattamente il sintomo lasciato
    // dalla deriva che questa versione corregge.
    if (corretto.0 - grezzo.0).abs() > 0.5 || (corretto.1 - grezzo.1).abs() > 0.5 {
        log_debug("pill: posizione salvata fuori dallo schermo, riportata dentro");
        save_anchor(app, corretto);
    }

    corretto
}

#[cfg(target_os = "macos")]
pub fn save_anchor(app: &AppHandle, anchor: (f64, f64)) {
    use tauri_plugin_store::StoreExt;

    if let Ok(store) = app.store(STORE_FILE) {
        store.set(
            ANCHOR_KEY,
            serde_json::json!({ "x": anchor.0, "y": anchor.1 }),
        );
    }
}

/// Il centro della pill adesso, dedotto da posizione e misura della finestra.
///
/// Serve dopo un trascinamento: quello che l'utente ha spostato e la finestra,
/// ma quello che vuole ritrovare al suo posto e la pill, che dentro la finestra
/// sta al centro e cambia misura a ogni fase.
#[cfg(target_os = "macos")]
pub fn current_anchor(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_webview_window(WINDOW_LABEL)?;
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?.to_logical::<f64>(scale);
    let size = window.outer_size().ok()?.to_logical::<f64>(scale);

    Some((
        position.x + size.width / 2.0,
        position.y + size.height / 2.0,
    ))
}

/// Da la finestra alla misura della fase, tenendo fermo il centro della pill.
#[cfg(target_os = "macos")]
fn apply_geometry(app: &AppHandle, phase: &'static str) {
    let (larghezza, altezza) = window_size(phase);
    let anchor = load_anchor(app);

    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };

    let colloca = move |window: tauri::WebviewWindow| {
        let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
            width: larghezza,
            height: altezza,
        }));
        let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition {
            x: anchor.0 - larghezza / 2.0,
            y: anchor.1 - altezza / 2.0,
        }));
    };

    let attuale = window
        .outer_size()
        .ok()
        .and_then(|size| window.scale_factor().ok().map(|s| size.to_logical::<f64>(s)));
    let sta_crescendo = attuale.map(|s| larghezza >= s.width).unwrap_or(true);

    if sta_crescendo {
        colloca(window);
        return;
    }

    // Si ritira: prima finisce l'animazione, poi la finestra si stringe. Al
    // contrario la pill verrebbe tagliata mentre rientra.
    let generazione = GEOMETRY_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        thread::sleep(SHRINK_DELAY);

        // Nel frattempo puo essere arrivata un'altra fase: quella comanda.
        if GEOMETRY_GENERATION.load(Ordering::SeqCst) == generazione {
            colloca(window);
        }
    });
}

static GEOMETRY_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Vero se lo spostamento appena avvenuto e opera della mano dell'utente.
///
/// Si chiede al sistema se il pulsante sinistro sia premuto adesso. Nessuno
/// trascina una finestra senza tenere premuto, e noi non premiamo mai: la
/// distinzione e netta e non dipende da come cadono i tempi.
///
/// Il tentativo precedente era una guardia a tempo, alzata mentre muovevamo noi
/// e riabbassata dopo sessanta millisecondi. Non poteva reggere. Ridimensionare
/// e riposizionare sono due operazioni distinte, e cambiando l'altezza AppKit
/// tiene fermo il bordo inferiore: il bordo superiore si sposta da solo, e il
/// sistema lo segnala come uno spostamento. Se quel segnale arrivava fuori dalla
/// finestra dei sessanta millisecondi veniva preso per un gesto dell'utente, e
/// il centro salvato scivolava di qualche punto. A ogni dettatura un altro po',
/// finche non usciva dallo schermo e veniva riportato al bordo: da fuori sembra
/// che la pill torni da sola alla posizione predefinita.
#[cfg(target_os = "macos")]
pub fn move_is_from_user() -> bool {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};

    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

#[cfg(target_os = "macos")]
pub fn create(app: &AppHandle) -> Result<(), String> {
    use tauri::WebviewUrl;
    use tauri_nspanel::{CollectionBehavior, PanelBuilder, PanelLevel, StyleMask};

    if app.get_webview_window(WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let anchor = load_anchor(app);
    let (larghezza, altezza) = window_size("idle");

    PanelBuilder::<_, PillPanel>::new(app, WINDOW_LABEL)
        .url(WebviewUrl::App("pill.html".into()))
        .title("Therminal Voice")
        .position(tauri::Position::Logical(tauri::LogicalPosition {
            x: anchor.0 - larghezza / 2.0,
            y: anchor.1 - altezza / 2.0,
        }))
        .size(tauri::Size::Logical(tauri::LogicalSize {
            width: larghezza,
            height: altezza,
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
        // La finestra intercetta il mouse, perche la pill si deve poter
        // afferrare e spostare. E' il motivo per cui la finestra si stringe
        // attorno al contenuto a ogni fase: ogni punto in piu sarebbe un punto
        // dello schermo dove i click dell'utente spariscono senza spiegazione.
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

    // Si chiede alla finestra come sta, invece di ricordarselo.
    //
    // Ricordarselo ha gia fallito una volta, in un modo istruttivo: la prima
    // richiesta di mostrarla partiva durante l'avvio, prima che il ciclo di
    // eventi girasse, quindi non aveva effetto. Ma il promemoria diceva
    // "mostrata", e da quel momento nessun tentativo successivo veniva piu
    // fatto. Un promemoria che puo mentire sullo stato del mondo e peggio di
    // nessun promemoria.
    let gia_visibile = app
        .get_webview_window(WINDOW_LABEL)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);

    if gia_visibile == visible {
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
    // Geometria e visibilita si toccano solo quando la fase cambia davvero. Il
    // livello audio arriva trenta volte al secondo e non ha niente da dire su
    // dove stia la finestra o se sia a schermo.
    let id = phase_id(state.phase);

    if LAST_APPLIED_PHASE.swap(id, Ordering::SeqCst) != id {
        #[cfg(target_os = "macos")]
        apply_geometry(app, state.phase);

        set_visible(app, visible);
    }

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
