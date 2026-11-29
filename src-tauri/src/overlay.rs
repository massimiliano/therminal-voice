//! La pill: un NSPanel non attivante che sta sopra tutto.
//!
//! La finestra è una tela trasparente di misura fissa. Non cambia mai misura e
//! si sposta solo quando la sposta l'utente: tutto il movimento della pill
//! (aprirsi, srotolare il testo, richiudersi) avviene dentro la pagina, in CSS.
//!
//! Prima la finestra si stringeva attorno alla pill, una misura per fase, per
//! non intercettare i clic attorno. Costava cinque cambi di misura a ogni
//! dettatura, ognuno coordinato a mano con un'animazione della pagina che
//! viaggia in un altro processo, e la pill cresceva dal centro: a ridosso di un
//! bordo dello schermo finiva tagliata, tempo e "Fatto" compresi.
//!
//! Ora i clic attorno non si intercettano perché la finestra li ignora tutti.
//! Un filo guarda dove sta il puntatore e la rende afferrabile solo mentre il
//! puntatore sta sopra la capsula. Chi clicca al volo, passando, clicca quello
//! che c'è sotto.
//!
//! La capsula ha una testina che non si sposta mai, ed è lì che sta il punto
//! salvato: il resto (tempo, parole, messaggi) si srotola accanto, verso destra
//! se c'è spazio sullo schermo e verso sinistra altrimenti.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::logger::log_debug;

pub const WINDOW_LABEL: &str = "pill";
pub const STATE_EVENT: &str = "pill-state";
const HOVER_EVENT: &str = "pill-hover";

/// Chiave con cui si ricorda dove l'utente ha messo la pill.
const ANCHOR_KEY: &str = "pillAnchor";
const STORE_FILE: &str = "settings.json";

// --- Misure, in punti logici. Devono restare uguali a quelle di pill.html. ---

/// La tela: la finestra, che non cambia mai misura.
const CANVAS_W: f64 = 484.0;
const CANVAS_H: f64 = 44.0;
/// Margine fra il bordo della tela e la capsula (il `padding` del body).
const CANVAS_PAD: f64 = 6.0;
/// La capsula a riposo: la testina.
const HEAD_W: f64 = 44.0;
const HEAD_H: f64 = 18.0;
/// L'altezza della capsula aperta.
const OPEN_H: f64 = 28.0;
/// La larghezza massima che la capsula può prendere.
const CAPSULE_MAX: f64 = CANVAS_W - 2.0 * CANVAS_PAD;
/// Distanza minima fra la capsula e il bordo dello schermo. Uguale al margine
/// della tela: così a ridosso di un bordo anche la tela sta tutta nello schermo.
const EDGE: f64 = CANVAS_PAD;

/// Distanza dal bordo inferiore dello schermo utile, quando la posizione non è
/// mai stata scelta dall'utente.
const BOTTOM_MARGIN: f64 = 12.0;

/// Un rettangolo: origine in alto a sinistra, larghezza, altezza.
type Rect = (f64, f64, f64, f64);

/// Quanto testo provvisorio entra nella pill. Si mostra la coda, cioè le
/// ultime parole dette: è lì che si vede se il servizio sta capendo.
const LIVE_TEXT_CHARS: usize = 44;

/// Le ultime parole di un testo, tagliate a un confine di parola.
fn tail_of(text: &str) -> String {
    let text = text.trim();
    let total = text.chars().count();

    if total <= LIVE_TEXT_CHARS {
        return text.to_string();
    }

    let tail: String = text.chars().skip(total - LIVE_TEXT_CHARS).collect();

    // Non si comincia a metà parola: si riparte dal primo spazio, se c'è.
    match tail.find(' ') {
        Some(space) if space + 1 < tail.len() => format!("…{}", &tail[space + 1..]),
        _ => format!("…{tail}"),
    }
}

/// Per quanto resta a schermo un messaggio.
///
/// Prima erano 2,6 secondi per tutti. Un messaggio che nessuno si aspettava,
/// in un angolo dello schermo, va prima notato e poi letto: una riga di
/// sessanta caratteri in 2,6 secondi non si finisce. Circa un secondo e mezzo
/// per accorgersene, poi il tempo di leggere.
pub fn reading_time(message: &str, action: &str) -> Duration {
    let caratteri = (message.chars().count() + action.chars().count()) as u64;

    Duration::from_millis((1500 + caratteri * 55).clamp(2600, 7000))
}

// --- Dove sta la pill -------------------------------------------------------

/// Riporta il centro della testina dentro lo schermo, tutta intera.
///
/// Il margine è quello della capsula aperta, che è più alta di quella a
/// riposo: una pill che sta a schermo a riposo e sborda appena si apre è lo
/// stesso difetto di prima visto da un'altra parte.
fn clamp_into(anchor: (f64, f64), area: Rect) -> (f64, f64) {
    let (x, y, larghezza, altezza) = area;
    let mezza_l = HEAD_W / 2.0 + EDGE;
    let mezza_a = OPEN_H / 2.0 + EDGE;

    // Uno schermo più piccolo della pill non esiste, ma `clamp` va in panico
    // se il minimo supera il massimo, e un panico qui toglie la pill a tutti.
    if larghezza < 2.0 * mezza_l || altezza < 2.0 * mezza_a {
        return anchor;
    }

    (
        anchor.0.clamp(x + mezza_l, x + larghezza - mezza_l),
        anchor.1.clamp(y + mezza_a, y + altezza - mezza_a),
    )
}

/// Vero se il nastro si deve srotolare verso sinistra.
///
/// Si preferisce la destra, che è il verso in cui si legge. Si va a sinistra
/// solo se a destra la capsula tutta aperta non starebbe nello schermo e a
/// sinistra sì. Si ragiona sulla larghezza massima, non su quella del momento:
/// il verso non deve cambiare fra una fase e l'altra.
fn unrolls_left(anchor: (f64, f64), area: Rect) -> bool {
    let (x, _, larghezza, _) = area;
    let sinistra = anchor.0 - HEAD_W / 2.0;
    let destra = anchor.0 + HEAD_W / 2.0;

    let ci_sta_a_destra = sinistra + CAPSULE_MAX + EDGE <= x + larghezza;
    let ci_sta_a_sinistra = destra - CAPSULE_MAX - EDGE >= x;

    !ci_sta_a_destra && ci_sta_a_sinistra
}

/// L'angolo in alto a sinistra della tela, dato il centro della testina.
fn canvas_origin(anchor: (f64, f64), reverse: bool) -> (f64, f64) {
    let x = if reverse {
        anchor.0 + HEAD_W / 2.0 + CANVAS_PAD - CANVAS_W
    } else {
        anchor.0 - HEAD_W / 2.0 - CANVAS_PAD
    };

    (x, anchor.1 - CANVAS_H / 2.0)
}

/// Il contrario: il centro della testina, data la posizione della tela.
fn anchor_from_canvas(origin: (f64, f64), reverse: bool) -> (f64, f64) {
    let x = if reverse {
        origin.0 + CANVAS_W - CANVAS_PAD - HEAD_W / 2.0
    } else {
        origin.0 + CANVAS_PAD + HEAD_W / 2.0
    };

    (x, origin.1 + CANVAS_H / 2.0)
}

/// Lo schermo a cui appartiene un punto: quello che lo contiene, o il più
/// vicino se il punto è finito fuori da tutti (un monitor staccato).
///
/// Prima si usava lo schermo sotto il cursore. Con due schermi voleva dire
/// che la pill lasciata sul secondo veniva tirata sul primo ogni volta che il
/// cursore stava lì.
fn pick_area(anchor: (f64, f64), areas: &[Rect]) -> Option<Rect> {
    let distanza = |area: &Rect| {
        let (x, y, larghezza, altezza) = *area;
        let dx = (x - anchor.0).max(anchor.0 - (x + larghezza)).max(0.0);
        let dy = (y - anchor.1).max(anchor.1 - (y + altezza)).max(0.0);
        dx * dx + dy * dy
    };

    areas
        .iter()
        .copied()
        .min_by(|a, b| distanza(a).total_cmp(&distanza(b)))
}

/// Il rettangolo in cui la capsula si può afferrare, data la sua larghezza.
fn capsule_rect(anchor: (f64, f64), reverse: bool, width: f64, height: f64) -> Rect {
    // Tre punti di abbondanza: mirare a una capsula alta diciotto punti non
    // deve chiedere precisione.
    const SLACK: f64 = 3.0;

    let sinistra = if reverse {
        anchor.0 + HEAD_W / 2.0 - width
    } else {
        anchor.0 - HEAD_W / 2.0
    };

    (
        sinistra - SLACK,
        anchor.1 - height / 2.0 - SLACK,
        width + 2.0 * SLACK,
        height + 2.0 * SLACK,
    )
}

fn contains(rect: Rect, point: (f64, f64)) -> bool {
    point.0 >= rect.0
        && point.0 <= rect.0 + rect.2
        && point.1 >= rect.1
        && point.1 <= rect.1 + rect.3
}

/// Quanto è larga e alta la capsula in un certo stato, a occhio.
///
/// La misura vera la conosce solo la pagina. Qui basta una stima per eccesso:
/// serve a decidere dove il puntatore "sta sopra", e sbagliare di qualche punto
/// in più costa un clic perso accanto alla pill mentre mostra un messaggio.
fn extent_of(state: &PillState) -> (f64, f64) {
    match state.phase {
        "recording" if state.text.is_empty() => (92.0, OPEN_H),
        "recording" => (384.0, OPEN_H),
        "error" | "note" => {
            let messaggio = state.message.chars().count() as f64 * 6.8;
            let rimedio = if state.action.is_empty() {
                0.0
            } else {
                52.0 + state.action.chars().count() as f64 * 6.4
            };

            ((56.0 + messaggio.min(292.0) + rimedio).min(CAPSULE_MAX), OPEN_H)
        }
        "idle" if !state.pending.is_empty() => (90.0, HEAD_H),
        _ => (HEAD_W, HEAD_H),
    }
}

// --- Stato condiviso --------------------------------------------------------

fn load_f64(cell: &AtomicU64) -> f64 {
    f64::from_bits(cell.load(Ordering::SeqCst))
}

fn store_f64(cell: &AtomicU64, value: f64) {
    cell.store(value.to_bits(), Ordering::SeqCst);
}

/// Il centro della testina, il verso del nastro e la misura della capsula
/// adesso. Li legge il filo del puntatore, molte volte al secondo, senza
/// passare dal thread principale.
static ANCHOR_X: AtomicU64 = AtomicU64::new(0);
static ANCHOR_Y: AtomicU64 = AtomicU64::new(0);
static REVERSE: AtomicBool = AtomicBool::new(false);
static EXTENT_W: AtomicU64 = AtomicU64::new(0);
static EXTENT_H: AtomicU64 = AtomicU64::new(0);
static PLACED: AtomicBool = AtomicBool::new(false);

/// L'utente sta trascinando la finestra.
static DRAGGING: AtomicBool = AtomicBool::new(false);
/// Quando è arrivato l'ultimo spostamento fatto dall'utente, in millisecondi
/// dall'avvio. Serve a distinguere un clic da un trascinamento breve.
static LAST_USER_MOVE_MS: AtomicU64 = AtomicU64::new(0);
static LAST_CLICK_MS: AtomicU64 = AtomicU64::new(0);

static HOVER: AtomicBool = AtomicBool::new(false);

/// L'ultimo stato pubblicato. Serve alla pagina quando si presenta dopo che è
/// già stato detto qualcosa, e a un clic per sapere su cosa è caduto.
static LAST_STATE: Mutex<Option<PillState>> = Mutex::new(None);

/// Ultima fase per cui la visibilità è stata controllata. Durante la dettatura
/// lo stato esce trenta volte al secondo per il livello audio, ma la fase
/// cambia poche volte: solo lì serve chiedere alla finestra come sta.
static LAST_APPLIED_PHASE: AtomicU64 = AtomicU64::new(0);

fn phase_id(phase: &str) -> u64 {
    match phase {
        "idle" => 1,
        "notReady" => 2,
        "recording" => 3,
        "working" => 4,
        "done" => 5,
        "error" => 6,
        "note" => 9,
        _ => 7,
    }
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// L'utente ha chiesto di non vederla. È l'unico motivo per cui la pill sparisce:
/// la fase non c'entra più.
///
/// A riposo la pill resta a schermo, minima e attenuata. Tenerla nascosta
/// sembrava discreto, ma toglie l'unica cosa che l'utente può guardare per
/// sapere se l'app è viva: senza, l'unico modo di scoprirlo è premere fn e
/// sperare. Wispr Flow tiene la sua barra sempre presente proprio per questo,
/// e la descrive come qualcosa che "segnala disponibilità senza rumore".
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
    /// Le ultime parole riconosciute mentre si parla. Vuoto fuori dalla
    /// registrazione, e quando l'utente non lo vuole vedere.
    pub text: String,
    /// Cosa fa ⌃⌘V adesso, detto in una parola ("riprova"). Vuoto se il
    /// messaggio non ha un rimedio da proporre.
    pub action: String,
    /// A riposo: c'è una dettatura che ⌃⌘V può ancora recuperare, e perché
    /// ("failed" o "cancelled"). Vuoto se non c'è niente in sospeso.
    pub pending: &'static str,
    /// Il nastro si srotola verso sinistra.
    pub reverse: bool,
}

impl PillState {
    fn of(phase: &'static str) -> Self {
        Self {
            phase,
            level: 0.0,
            elapsed_ms: 0,
            message: String::new(),
            text: String::new(),
            action: String::new(),
            pending: "",
            reverse: false,
        }
    }
}

// --- Schermi e posizione ----------------------------------------------------

/// Le aree utili di tutti gli schermi, in punti logici.
///
/// Utili e non intere: sotto c'è il Dock, e una pill che gli si appoggia sopra
/// copre le icone proprio mentre l'utente sta lavorando. Le misure dei monitor
/// arrivano in pixel fisici mentre la posizione delle finestre si esprime in
/// punti logici: su uno schermo Retina la differenza è un fattore due, ed è il
/// motivo per cui la pill una volta finiva fuori dallo schermo.
#[cfg(target_os = "macos")]
fn work_areas(app: &AppHandle) -> Vec<Rect> {
    let Ok(monitors) = app.available_monitors() else {
        return Vec::new();
    };

    monitors
        .iter()
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let area = monitor.work_area();
            let size = area.size.to_logical::<f64>(scale);
            let position = area.position.to_logical::<f64>(scale);

            (position.x, position.y, size.width, size.height)
        })
        .collect()
}

/// Dove sta il centro della testina quando l'utente non l'ha mai spostata: in
/// basso al centro dello schermo principale.
#[cfg(target_os = "macos")]
fn default_anchor(app: &AppHandle) -> (f64, f64) {
    let area = app.primary_monitor().ok().flatten().map(|monitor| {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let size = area.size.to_logical::<f64>(scale);
        let position = area.position.to_logical::<f64>(scale);

        (position.x, position.y, size.width, size.height)
    });

    match area {
        Some((x, y, larghezza, altezza)) => (
            x + larghezza / 2.0,
            y + altezza - BOTTOM_MARGIN - OPEN_H / 2.0,
        ),
        None => (400.0, 400.0),
    }
}

#[cfg(target_os = "macos")]
fn stored_anchor(app: &AppHandle) -> Option<(f64, f64)> {
    use tauri_plugin_store::StoreExt;

    let store = app.store(STORE_FILE).ok()?;
    let valore = store.get(ANCHOR_KEY)?;
    let x = valore.get("x")?.as_f64()?;
    let y = valore.get("y")?.as_f64()?;

    Some((x, y))
}

#[cfg(target_os = "macos")]
fn save_anchor(app: &AppHandle, anchor: (f64, f64)) {
    use tauri_plugin_store::StoreExt;

    if let Ok(store) = app.store(STORE_FILE) {
        store.set(
            ANCHOR_KEY,
            serde_json::json!({ "x": anchor.0, "y": anchor.1 }),
        );
    }
}

/// Mette la tela dove deve stare perché la testina cada sul punto voluto.
///
/// Si chiama alla nascita, dopo un trascinamento e ogni volta che la pill
/// torna a riposo: uno schermo staccato o una risoluzione cambiata non devono
/// lasciarla fuori dall'area visibile. Una pill fuori dallo schermo è
/// indistinguibile da un'app che non parte, ed è già successo una volta.
///
/// Restituisce vero se il verso del nastro è cambiato.
#[cfg(target_os = "macos")]
fn place(app: &AppHandle, wanted: Option<(f64, f64)>) -> bool {
    let salvato = stored_anchor(app);
    let grezzo = wanted
        .or(salvato)
        .unwrap_or_else(|| default_anchor(app));

    let area = pick_area(grezzo, &work_areas(app));
    let anchor = area.map(|area| clamp_into(grezzo, area)).unwrap_or(grezzo);
    let reverse = area.is_some_and(|area| unrolls_left(anchor, area));

    // Il punto si riscrive solo se è cambiato: perché l'utente ha spostato la
    // pill, o perché quello salvato era finito fuori dallo schermo.
    let spostato = salvato
        .map(|s| (s.0 - anchor.0).abs() > 0.5 || (s.1 - anchor.1).abs() > 0.5)
        .unwrap_or(wanted.is_some());

    if spostato {
        if wanted.is_none() {
            log_debug("pill: posizione salvata fuori dallo schermo, riportata dentro");
        }
        save_anchor(app, anchor);
    }

    let prima = PLACED.swap(true, Ordering::SeqCst).then(|| {
        (
            load_f64(&ANCHOR_X),
            load_f64(&ANCHOR_Y),
            REVERSE.load(Ordering::SeqCst),
        )
    });

    store_f64(&ANCHOR_X, anchor.0);
    store_f64(&ANCHOR_Y, anchor.1);
    REVERSE.store(reverse, Ordering::SeqCst);

    let (x, y) = canvas_origin(anchor, reverse);

    // Dopo un trascinamento la finestra sta dove l'ha lasciata la mano, che
    // non è per forza dove deve stare: va rimessa comunque. Negli altri casi
    // si tocca solo se qualcosa è cambiato.
    let da_muovere = wanted.is_some()
        || prima.map_or(true, |(px, py, pr)| {
            (px - anchor.0).abs() > 0.5 || (py - anchor.1).abs() > 0.5 || pr != reverse
        });

    if da_muovere {
        if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
            let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition {
                x,
                y,
            }));
        }
    }

    prima.is_some_and(|(_, _, pr)| pr != reverse)
}

/// Vero se lo spostamento appena avvenuto è opera della mano dell'utente.
///
/// Si chiede al sistema se il pulsante sinistro sia premuto adesso. Nessuno
/// trascina una finestra senza tenere premuto, e noi non premiamo mai: la
/// distinzione è netta e non dipende da come cadono i tempi.
#[cfg(target_os = "macos")]
pub fn move_is_from_user() -> bool {
    button_down()
}

#[cfg(target_os = "macos")]
fn button_down() -> bool {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};

    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

/// Dove sta il puntatore, nelle stesse coordinate delle finestre: punti, con
/// l'origine in alto a sinistra dello schermo principale.
#[cfg(target_os = "macos")]
fn pointer() -> Option<(f64, f64)> {
    use objc2_core_graphics::CGEvent;

    let event = CGEvent::new(None)?;
    let point = CGEvent::location(Some(&event));

    Some((point.x, point.y))
}

/// La finestra della pill è stata spostata dall'utente: lo si annota, e il
/// filo del puntatore farà i conti quando il tasto viene rilasciato.
#[cfg(target_os = "macos")]
pub fn note_user_move() {
    LAST_USER_MOVE_MS.store(now_ms(), Ordering::SeqCst);
    DRAGGING.store(true, Ordering::SeqCst);
}

/// Il trascinamento è finito: la testina è dove l'utente l'ha lasciata.
///
/// Quello che si è spostato è la tela, ma quello che l'utente vuole ritrovare
/// al suo posto è la testina. Si ricava il suo centro dalla posizione della
/// tela, lo si riporta nello schermo se serve, e si decide di nuovo da che
/// parte srotolare il nastro: vicino al bordo destro, ora, va a sinistra.
#[cfg(target_os = "macos")]
fn finish_drag(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };

    let (Ok(scale), Ok(position)) = (window.scale_factor(), window.outer_position()) else {
        return;
    };

    let position = position.to_logical::<f64>(scale);
    let reverse = REVERSE.load(Ordering::SeqCst);
    let lasciata = anchor_from_canvas((position.x, position.y), reverse);

    let verso_cambiato = place(app, Some(lasciata));

    log_debug(format!(
        "pill: spostata a {:.0}, {:.0}, nastro verso {}",
        load_f64(&ANCHOR_X),
        load_f64(&ANCHOR_Y),
        if REVERSE.load(Ordering::SeqCst) { "sinistra" } else { "destra" }
    ));

    if verso_cambiato {
        resend(app);
    }
}

// --- Il puntatore -----------------------------------------------------------

/// Dice alla finestra se deve ricevere il mouse o lasciarlo passare.
#[cfg(target_os = "macos")]
fn set_click_through(app: &AppHandle, through: bool) {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let _ = window.set_ignore_cursor_events(through);
    }
}

/// Il filo che guarda il puntatore.
///
/// La finestra della pill non è mai quella attiva, e a una finestra non attiva
/// macOS non consegna i movimenti del mouse: la pagina non può sapere da sola
/// se il puntatore le sta sopra. Lo si chiede al sistema, qualche volta al
/// secondo, e si fanno due cose: si rende la finestra afferrabile solo mentre
/// il puntatore sta sulla capsula, e lo si dice alla pagina, che la accende.
///
/// Guardare costa due chiamate di sistema e nessun passaggio dal thread
/// principale. Lontano dalla pill si guarda quattro volte al secondo, vicino
/// venti: abbastanza perché chi si ferma sulla capsula per prenderla la trovi
/// pronta, poco perché non si veda in nessun conto dell'energia.
#[cfg(target_os = "macos")]
fn start_pointer_watch(app: AppHandle) {
    let avviato = thread::Builder::new()
        .name("puntatore-pill".into())
        .spawn(move || {
            let mut afferrabile = false;

            loop {
                let premuto = button_down();

                if DRAGGING.load(Ordering::SeqCst) && !premuto {
                    DRAGGING.store(false, Ordering::SeqCst);
                    finish_drag(&app);
                }

                let anchor = (load_f64(&ANCHOR_X), load_f64(&ANCHOR_Y));
                let capsula = capsule_rect(
                    anchor,
                    REVERSE.load(Ordering::SeqCst),
                    load_f64(&EXTENT_W),
                    load_f64(&EXTENT_H),
                );

                let punto = pointer();
                let sopra = PLACED.load(Ordering::SeqCst)
                    && !USER_HIDDEN.load(Ordering::SeqCst)
                    && punto.is_some_and(|punto| contains(capsula, punto));

                // Una volta premuto sulla capsula resta afferrabile finché il
                // tasto non torna su: durante un trascinamento il puntatore
                // può correre più della finestra.
                let serve = sopra || DRAGGING.load(Ordering::SeqCst) || (afferrabile && premuto);

                if serve != afferrabile {
                    afferrabile = serve;
                    set_click_through(&app, !serve);
                    log_debug(if serve {
                        "pill: puntatore sopra, afferrabile"
                    } else {
                        "pill: puntatore via, i clic passano"
                    });
                }

                if HOVER.swap(sopra, Ordering::SeqCst) != sopra {
                    let _ = app.emit_to(
                        tauri::EventTarget::webview_window(WINDOW_LABEL),
                        HOVER_EVENT,
                        sopra,
                    );
                }

                let vicino = punto.is_some_and(|punto| {
                    let largo = (
                        capsula.0 - 160.0,
                        capsula.1 - 160.0,
                        capsula.2 + 320.0,
                        capsula.3 + 320.0,
                    );
                    contains(largo, punto)
                });

                thread::sleep(Duration::from_millis(if afferrabile || vicino {
                    50
                } else {
                    250
                }));
            }
        });

    if let Err(error) = avviato {
        // Senza questo filo la finestra lascia passare tutti i clic: la pill
        // si vede e funziona, solo non si può spostare. Meglio così che una
        // striscia di schermo che i clic non attraversano.
        log_debug(format!("pill: filo del puntatore non avviato: {error}"));
    }
}

/// Il tasto del mouse è sceso sulla capsula.
///
/// Da qui non si sa ancora se sia un clic o l'inizio di un trascinamento: la
/// pagina vede la pressione ma non il rilascio, che se lo prende il
/// trascinamento della finestra. Si aspetta che il tasto torni su: se nel
/// frattempo la finestra non si è mossa, era un clic.
#[cfg(target_os = "macos")]
pub fn pressed(app: &AppHandle) {
    const CLICK_WITHIN: Duration = Duration::from_millis(400);

    let app = app.clone();
    let inizio_ms = now_ms();

    thread::spawn(move || {
        let inizio = Instant::now();

        while button_down() {
            if inizio.elapsed() > CLICK_WITHIN {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }

        // Gli avvisi di spostamento arrivano dal thread principale, e l'ultimo
        // può essere ancora in viaggio quando il tasto è già tornato su.
        thread::sleep(Duration::from_millis(40));

        if LAST_USER_MOVE_MS.load(Ordering::SeqCst) >= inizio_ms {
            return;
        }

        clicked(&app);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn pressed(_app: &AppHandle) {}

/// Un clic sulla capsula.
///
/// Quando la pill chiede qualcosa, un clic lo fa: se non è pronta apre la
/// finestra, che dice cosa manca; se c'è una dettatura da recuperare la
/// recupera, come ⌃⌘V. Quando non chiede niente serve un doppio clic per
/// aprire la finestra: la pill sta sopra tutto, e un clic finito lì per
/// sbaglio non deve far comparire una finestra davanti al lavoro.
#[cfg(target_os = "macos")]
fn clicked(app: &AppHandle) {
    const DOUBLE_WITHIN_MS: u64 = 500;

    let stato = LAST_STATE.lock().ok().and_then(|stato| stato.clone());
    let Some(stato) = stato else {
        return;
    };

    match stato.phase {
        "notReady" => {
            log_debug("pill: clic, non pronta: apro la finestra");
            crate::show_settings_window(app);
        }
        "idle" if !stato.pending.is_empty() => {
            log_debug("pill: clic, recupero la dettatura in sospeso");
            crate::coordinator::send(crate::coordinator::Command::PasteLast);
        }
        "error" | "note" if !stato.action.is_empty() => {
            log_debug("pill: clic sul messaggio, recupero la dettatura in sospeso");
            crate::coordinator::send(crate::coordinator::Command::PasteLast);
        }
        "idle" => {
            let adesso = now_ms();
            let precedente = LAST_CLICK_MS.swap(adesso, Ordering::SeqCst);

            if precedente != 0 && adesso.saturating_sub(precedente) <= DOUBLE_WITHIN_MS {
                LAST_CLICK_MS.store(0, Ordering::SeqCst);
                log_debug("pill: doppio clic, apro la finestra");
                crate::show_settings_window(app);
            }
        }
        _ => {}
    }
}

// --- Nascita e visibilità ---------------------------------------------------

#[cfg(target_os = "macos")]
pub fn create(app: &AppHandle) -> Result<(), String> {
    use tauri::WebviewUrl;
    use tauri_nspanel::{CollectionBehavior, PanelBuilder, PanelLevel, StyleMask};

    if app.get_webview_window(WINDOW_LABEL).is_some() {
        return Ok(());
    }

    store_f64(&EXTENT_W, HEAD_W);
    store_f64(&EXTENT_H, HEAD_H);

    PanelBuilder::<_, PillPanel>::new(app, WINDOW_LABEL)
        .url(WebviewUrl::App("pill.html".into()))
        .title("Therminal Voice")
        .size(tauri::Size::Logical(tauri::LogicalSize {
            width: CANVAS_W,
            height: CANVAS_H,
        }))
        // Livello status: sopra le finestre normali e sopra il Dock.
        .level(PanelLevel::Status)
        .has_shadow(false)
        .transparent(true)
        .no_activate(true)
        .corner_radius(0.0)
        .style_mask(StyleMask::empty().borderless().nonactivating_panel())
        // Senza `full_screen_auxiliary` la pill sparisce quando l'utente è in
        // un'app a schermo intero, che è proprio quando serve.
        .collection_behavior(
            CollectionBehavior::new()
                .can_join_all_spaces()
                .full_screen_auxiliary()
                .stationary()
                .ignores_cycle(),
        )
        .with_window(|window| {
            window
                .decorations(false)
                .transparent(true)
                .focusable(false)
                // Senza questo macOS sospende la webview della pill dopo circa
                // sette secondi che è nascosta: i timer si fermano, le animazioni
                // si congelano, e alla comparsa successiva si vede lo stato
                // vecchio.
                .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        })
        .build()
        .map_err(|error| format!("pannello della pill non creato: {error}"))?;

    // I clic passano, da subito e finché il puntatore non sta sulla capsula.
    // La tela è larga quasi cinquecento punti e sta sopra tutto: se li
    // intercettasse sarebbe una striscia di schermo morta.
    set_click_through(app, true);
    place(app, None);
    start_pointer_watch(app.clone());

    log_debug(format!(
        "pill creata come NSPanel non attivante, testina a {:.0}, {:.0}, nastro verso {}",
        load_f64(&ANCHOR_X),
        load_f64(&ANCHOR_Y),
        if REVERSE.load(Ordering::SeqCst) { "sinistra" } else { "destra" }
    ));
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
    // Ricordarselo ha già fallito una volta, in un modo istruttivo: la prima
    // richiesta di mostrarla partiva durante l'avvio, prima che il ciclo di
    // eventi girasse, quindi non aveva effetto. Ma il promemoria diceva
    // "mostrata", e da quel momento nessun tentativo successivo veniva più
    // fatto. Un promemoria che può mentire sullo stato del mondo è peggio di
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
    // qualsiasi non dà errore e non ha effetto: la finestra risulta mostrata e
    // resta invisibile, che è il guasto più difficile da diagnosticare di tutti.
    let _ = app.clone().run_on_main_thread(move || {
        let Ok(panel) = app.get_webview_panel(WINDOW_LABEL) else {
            log_debug("pill: pannello non trovato");
            return;
        };

        if visible {
            // `order_front_regardless` invece di `make_key_and_order_front`:
            // mette la finestra davanti senza attivare l'app, che è esattamente
            // quello che serve mentre l'utente sta scrivendo altrove.
            panel.order_front_regardless();
        } else {
            panel.hide();
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn set_visible(_app: &AppHandle, _visible: bool) {}

// --- Pubblicare lo stato ----------------------------------------------------

fn emit(app: &AppHandle, state: &PillState) {
    // Mirato sulla finestra della pill, non in broadcast: un emit globale ha
    // già mostrato di non raggiungere in modo affidabile tutte le webview, e
    // mandare trenta stati al secondo a chiunque ascolti è spreco puro.
    let _ = app.emit_to(
        tauri::EventTarget::webview_window(WINDOW_LABEL),
        STATE_EVENT,
        state,
    );
}

fn publish(app: &AppHandle, mut state: PillState) {
    state.reverse = REVERSE.load(Ordering::SeqCst);

    let (larghezza, altezza) = extent_of(&state);
    store_f64(&EXTENT_W, larghezza);
    store_f64(&EXTENT_H, altezza);

    // La visibilità si controlla solo quando la fase cambia davvero. Il
    // livello audio arriva trenta volte al secondo e non ha niente da dire sul
    // fatto che la finestra sia a schermo.
    let id = phase_id(state.phase);
    if LAST_APPLIED_PHASE.swap(id, Ordering::SeqCst) != id {
        set_visible(app, true);
    }

    emit(app, &state);

    if let Ok(mut ultimo) = LAST_STATE.lock() {
        *ultimo = Some(state);
    }
}

/// Ripete alla pagina l'ultimo stato.
///
/// La pagina lo chiede quando ha finito di caricarsi. Lo stato pubblicato
/// prima, a un documento che non stava ancora ascoltando, è andato perso: e se
/// era "non pronta", la pill restava a dire "pronta" finché qualcosa non
/// cambiava.
pub fn resend(app: &AppHandle) {
    let stato = LAST_STATE
        .lock()
        .ok()
        .and_then(|stato| stato.clone())
        .unwrap_or_else(|| PillState::of("idle"));

    let stato = PillState {
        reverse: REVERSE.load(Ordering::SeqCst),
        ..stato
    };

    emit(app, &stato);

    let _ = app.emit_to(
        tauri::EventTarget::webview_window(WINDOW_LABEL),
        HOVER_EVENT,
        HOVER.load(Ordering::SeqCst),
    );
}

/// A riposo, con l'indicazione se l'app sia davvero pronta a dettare.
///
/// La differenza fra "pronta" e "non pronta" è la ragione per cui la pill resta
/// a schermo. Un permesso revocato o una chiave mancante prima si scoprivano
/// solo premendo fn e non ottenendo niente, che dall'esterno è indistinguibile
/// da un guasto.
///
/// A riposo la pill dice anche se c'è una dettatura che non è diventata testo
/// e si può ancora recuperare. Il messaggio d'errore dura qualche secondo;
/// l'audio resta mezz'ora, e chi in quel momento guardava altrove non aveva
/// modo di saperlo.
pub fn publish_idle(app: &AppHandle, ready: bool) {
    // Il momento giusto per controllare che la pill sia ancora nello schermo:
    // non c'è niente in corso e nessuno sta aspettando.
    #[cfg(target_os = "macos")]
    if !DRAGGING.load(Ordering::SeqCst) {
        place(app, None);
    }

    let pending = match crate::pending::waiting() {
        Some(crate::pending::State::Failed) => "failed",
        Some(crate::pending::State::Cancelled) => "cancelled",
        _ => "",
    };

    publish(
        app,
        PillState {
            pending: if ready { pending } else { "" },
            ..PillState::of(if ready { "idle" } else { "notReady" })
        },
    );
}

/// Vero se la pill è a riposo: non sta registrando, lavorando né mostrando
/// un messaggio. Chi vuole aggiornare lo stato di riposo da fuori dal
/// coordinatore lo chiede prima, per non cancellare un messaggio a metà.
pub fn is_resting() -> bool {
    matches!(LAST_APPLIED_PHASE.load(Ordering::SeqCst), 0 | 1 | 2)
}

/// Nasconde o rimostra la pill su richiesta dell'utente.
///
/// Un indicatore sempre a schermo è utile finché non dà fastidio. La critica
/// più ricorrente a Wispr Flow è proprio che la sua barra copre il pulsante
/// Invia di Gmail e i controlli delle videochiamate, quindi la via d'uscita
/// deve esserci ed essere a un clic.
pub fn set_user_hidden(app: &AppHandle, hidden: bool) {
    USER_HIDDEN.store(hidden, Ordering::SeqCst);
    set_visible(app, !hidden);
}

pub fn is_user_hidden() -> bool {
    USER_HIDDEN.load(Ordering::SeqCst)
}

pub fn publish_recording(app: &AppHandle, elapsed_ms: u64, text: &str) {
    #[cfg(target_os = "macos")]
    let level = crate::macos::audio::get_audio_level();
    #[cfg(not(target_os = "macos"))]
    let level = 0.0;

    publish(
        app,
        PillState {
            level,
            elapsed_ms,
            text: tail_of(text),
            ..PillState::of("recording")
        },
    );
}

pub fn publish_working(app: &AppHandle) {
    publish(app, PillState::of("working"));
}

pub fn publish_done(app: &AppHandle) {
    publish(app, PillState::of("done"));
}

/// Qualcosa non ha funzionato. `action` dice cosa fa ⌃⌘V adesso ("riprova"),
/// ed è vuoto quando non c'è niente da recuperare.
///
/// Il rimedio viaggia separato dal motivo perché nella pill non si accorcia
/// mai: quando erano una frase sola, i puntini di sospensione cadevano proprio
/// su "⌃⌘V per riprovare".
pub fn publish_error(app: &AppHandle, message: &str, action: &str) {
    publish(
        app,
        PillState {
            message: message.trim().trim_end_matches('.').to_string(),
            action: action.to_string(),
            ..PillState::of("error")
        },
    );
}

/// Una cosa da dire che non è un errore: stessa forma, senza il rosa.
pub fn publish_note(app: &AppHandle, message: &str, action: &str) {
    publish(
        app,
        PillState {
            message: message.trim().trim_end_matches('.').to_string(),
            action: action.to_string(),
            ..PillState::of("note")
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo schermo del MacBook Air da cui è partita la correzione: 1470 punti
    /// di larghezza, area utile fra la barra dei menu e il Dock.
    const SCHERMO: Rect = (0.0, 25.0, 1470.0, 890.0);

    /// La posizione vera: salvata a 24 punti dal bordo destro. Con la pill
    /// che cresceva dal centro, a riposo 22 punti finivano fuori dallo
    /// schermo, e mentre si registrava spariva il tempo.
    #[test]
    fn a_ridosso_del_bordo_la_testina_resta_tutta_nello_schermo() {
        let anchor = clamp_into((1446.0, 821.0), SCHERMO);

        assert_eq!(anchor, (1470.0 - HEAD_W / 2.0 - EDGE, 821.0));

        let (x, _, larghezza, _) = capsule_rect(anchor, true, HEAD_W, HEAD_H);
        assert!(x + larghezza <= 1470.0);
    }

    #[test]
    fn vicino_al_bordo_destro_il_nastro_va_a_sinistra() {
        let anchor = clamp_into((1446.0, 821.0), SCHERMO);

        assert!(unrolls_left(anchor, SCHERMO));

        // Tutta aperta, la capsula sta ancora nello schermo.
        let (x, _, larghezza, _) = capsule_rect(anchor, true, CAPSULE_MAX, OPEN_H);
        assert!(x >= 0.0 && x + larghezza <= 1470.0);
    }

    #[test]
    fn al_centro_e_a_sinistra_il_nastro_va_a_destra() {
        assert!(!unrolls_left((735.0, 880.0), SCHERMO));
        assert!(!unrolls_left((40.0, 400.0), SCHERMO));
    }

    /// Uno schermo così stretto da non contenere la capsula aperta da nessuna
    /// parte: si resta sul verso in cui si legge.
    #[test]
    fn se_non_ci_sta_da_nessuna_parte_resta_a_destra() {
        assert!(!unrolls_left((200.0, 100.0), (0.0, 0.0, 400.0, 300.0)));
    }

    #[test]
    fn la_testina_cade_sul_punto_salvato_in_tutti_e_due_i_versi() {
        for reverse in [false, true] {
            let origine = canvas_origin((900.0, 500.0), reverse);

            assert_eq!(anchor_from_canvas(origine, reverse), (900.0, 500.0));

            // Il centro della capsula a riposo, calcolato come lo disegna la
            // pagina: a un margine dal bordo della tela, dal lato della testina.
            let centro = if reverse {
                origine.0 + CANVAS_W - CANVAS_PAD - HEAD_W / 2.0
            } else {
                origine.0 + CANVAS_PAD + HEAD_W / 2.0
            };
            assert_eq!(centro, 900.0);
            assert_eq!(origine.1 + CANVAS_H / 2.0, 500.0);
        }
    }

    #[test]
    fn un_punto_fuori_dallo_schermo_torna_dentro() {
        assert_eq!(
            clamp_into((5000.0, -40.0), SCHERMO),
            (1470.0 - HEAD_W / 2.0 - EDGE, 25.0 + OPEN_H / 2.0 + EDGE)
        );
    }

    #[test]
    fn uno_schermo_minuscolo_non_manda_in_panico() {
        assert_eq!(clamp_into((10.0, 10.0), (0.0, 0.0, 20.0, 20.0)), (10.0, 10.0));
    }

    /// Con due schermi la pill resta su quello dove l'utente l'ha messa,
    /// ovunque stia il cursore.
    #[test]
    fn la_pill_appartiene_allo_schermo_che_la_contiene() {
        let secondo: Rect = (1470.0, 0.0, 1920.0, 1080.0);
        let schermi = [SCHERMO, secondo];

        assert_eq!(pick_area((2000.0, 500.0), &schermi), Some(secondo));
        assert_eq!(pick_area((700.0, 500.0), &schermi), Some(SCHERMO));
    }

    /// Staccato il secondo schermo, il punto salvato non sta più da nessuna
    /// parte: va sullo schermo più vicino.
    #[test]
    fn un_punto_rimasto_senza_schermo_va_sul_piu_vicino() {
        assert_eq!(pick_area((2000.0, 500.0), &[SCHERMO]), Some(SCHERMO));
        assert_eq!(pick_area((2000.0, 500.0), &[]), None);
    }

    #[test]
    fn il_puntatore_sta_sopra_solo_dove_c_e_la_capsula() {
        let anchor = (1444.0, 821.0);
        let riposo = capsule_rect(anchor, true, HEAD_W, HEAD_H);

        assert!(contains(riposo, (1444.0, 821.0)));
        assert!(contains(riposo, (1424.0, 815.0)));
        // Cento punti a sinistra c'è la tela, trasparente: lì i clic passano.
        assert!(!contains(riposo, (1344.0, 821.0)));

        // Mentre mostra il testo la capsula arriva fin lì.
        let aperta = capsule_rect(anchor, true, 384.0, OPEN_H);
        assert!(contains(aperta, (1344.0, 821.0)));
    }

    #[test]
    fn la_misura_stimata_non_supera_mai_la_tela() {
        let lungo = PillState {
            message: "x".repeat(400),
            action: "la recupera".into(),
            ..PillState::of("error")
        };

        assert!(extent_of(&lungo).0 <= CAPSULE_MAX);
        assert!(extent_of(&lungo).0 > 400.0);
        assert_eq!(extent_of(&PillState::of("idle")), (HEAD_W, HEAD_H));
        assert_eq!(extent_of(&PillState::of("done")), (HEAD_W, HEAD_H));
    }

    #[test]
    fn un_messaggio_lungo_resta_piu_a_lungo() {
        let corto = reading_time("Annullata", "la recupera");
        let lungo = reading_time(
            "ElevenLabs ha chiuso la connessione prima dell'ultima conferma",
            "riprova",
        );

        assert!(corto >= Duration::from_millis(2600));
        assert!(lungo > corto);
        assert!(lungo <= Duration::from_millis(7000));
    }

    #[test]
    fn un_testo_corto_si_mostra_intero() {
        assert_eq!(tail_of("  Apri il file.  "), "Apri il file.");
    }

    #[test]
    fn di_un_testo_lungo_restano_le_ultime_parole_intere() {
        let tail = tail_of("Scrivi a Massimiliano che il deploy su Vercel è andato bene e che domani sistemiamo");

        assert!(tail.starts_with('…'));
        assert!(tail.ends_with("domani sistemiamo"));
        assert!(tail.chars().count() <= LIVE_TEXT_CHARS + 1);
        // Dopo i puntini comincia una parola, non il pezzo di una.
        assert!("Scrivi a Massimiliano che il deploy su Vercel è andato bene e che domani sistemiamo"
            .split(' ')
            .any(|word| tail[3..].starts_with(word)));
    }

    /// Le lettere accentate occupano più di un byte: tagliare contando i byte
    /// spezzerebbe un carattere e manderebbe in panico la pill.
    #[test]
    fn il_taglio_conta_i_caratteri_non_i_byte() {
        let text = "è".repeat(120);
        let tail = tail_of(&text);

        assert_eq!(tail.chars().count(), LIVE_TEXT_CHARS + 1);
    }
}
