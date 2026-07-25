//! Livello e comportamento della finestra della pill su macOS.
//!
//! `alwaysOnTop` di Tauri alza la finestra sopra le finestre normali, ma non basta:
//! resta sotto i pannelli di sistema e sparisce quando l'utente passa a un'app a
//! schermo intero, che e proprio il momento in cui una dettatura serve di piu.

use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSWindow, NSWindowCollectionBehavior};
use tauri::{Runtime, WebviewWindow};

use crate::logger::log_debug;

/// Sopra i pannelli fluttuanti e le finestre di sistema ordinarie, sotto gli allarmi.
/// Corrisponde a NSStatusWindowLevel.
const STATUS_WINDOW_LEVEL: isize = 25;

/// Fa stare la finestra sopra ogni cosa, in tutti gli spazi e anche sopra le app
/// a schermo intero, senza mai rubare il fuoco all'app in cui si sta scrivendo.
pub fn pin_above_everything<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    let ns_window = window.ns_window().map_err(|error| error.to_string())?;

    if ns_window.is_null() {
        return Err("finestra nativa non disponibile".into());
    }

    // La finestra e viva per tutta la durata dell'app: prendiamo un riferimento
    // senza trasferirne la proprieta.
    let ns_window: Retained<NSWindow> =
        unsafe { Retained::retain(ns_window as *mut NSWindow) }.ok_or("finestra nativa nulla")?;

    ns_window.setLevel(STATUS_WINDOW_LEVEL);

    // CanJoinAllSpaces: la pill segue l'utente fra le scrivanie.
    // FullScreenAuxiliary: resta visibile sopra le app a schermo intero.
    // Stationary: non scivola via durante l'animazione di cambio spazio.
    ns_window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );

    // Senza questo la pill comparirebbe nel commutatore di finestre.
    ns_window.setHidesOnDeactivate(false);

    // `transparent: true` di Tauri agisce sulla webview, non sulla finestra che la
    // contiene: senza queste due righe resta un rettangolo opaco attorno alla pill,
    // ed e il difetto piu visibile possibile per un elemento che galleggia sopra
    // tutte le altre app. Si ottiene lo stesso risultato di `macOSPrivateApi` senza
    // dipendere da API private.
    ns_window.setOpaque(false);
    unsafe { ns_window.setBackgroundColor(Some(&NSColor::clearColor())) };
    // L'ombra di sistema disegnerebbe il contorno del rettangolo, non della pill.
    ns_window.setHasShadow(false);

    log_debug("pill fissata sopra tutte le finestre e gli spazi");
    Ok(())
}

/// Porta la pill a schermo senza attivarla e senza togliere il fuoco all'app in cui
/// si sta scrivendo.
///
/// `show()` di Tauri non basta per una finestra di questo tipo: risulta visibile per
/// l'applicazione ma non viene ordinata nello stack del window server, quindi non
/// compare. `orderFrontRegardless` e il metodo previsto per gli overlay che devono
/// apparire mentre un'altra applicazione e in primo piano.
pub fn order_front_without_focus<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    let ns_window = window.ns_window().map_err(|error| error.to_string())?;

    if ns_window.is_null() {
        return Err("finestra nativa non disponibile".into());
    }

    let ns_window: Retained<NSWindow> =
        unsafe { Retained::retain(ns_window as *mut NSWindow) }.ok_or("finestra nativa nulla")?;

    ns_window.orderFrontRegardless();
    Ok(())
}

/// Toglie la pill dallo schermo senza distruggerla.
pub fn order_out<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    let ns_window = window.ns_window().map_err(|error| error.to_string())?;

    if ns_window.is_null() {
        return Err("finestra nativa non disponibile".into());
    }

    let ns_window: Retained<NSWindow> =
        unsafe { Retained::retain(ns_window as *mut NSWindow) }.ok_or("finestra nativa nulla")?;

    unsafe { ns_window.orderOut(None) };
    Ok(())
}
