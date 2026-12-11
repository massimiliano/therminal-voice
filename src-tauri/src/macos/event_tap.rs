//! Ascolto dei modificatori globali su macOS tramite CGEventTap.
//!
//! Serve per il gesto centrale della dettatura: tieni premuto un tasto e parli.
//! Il plugin global-shortcut di Tauri non copre questo caso perche registra
//! combinazioni con un tasto finale, mentre qui il tasto **e** il modificatore
//! (fn da solo, oppure due modificatori insieme).
//!
//! Il tap gira in sola lettura: osserva gli eventi e non li altera ne li consuma,
//! quindi tenere premuto fn continua a fare quello che farebbe normalmente.
//!
//! Richiede il permesso di Accessibilita. Senza, CGEventTapCreate ritorna None:
//! non e un errore da nascondere, e il segnale che va mostrato l'onboarding.

use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use objc2_core_foundation::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFMachPort, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

use crate::logger::log_debug;

static TAP_STARTED: AtomicBool = AtomicBool::new(false);
static TAP_RECEIVED_EVENT: AtomicBool = AtomicBool::new(false);

/// Ogni quanto verificare che il tap sia ancora vivo. Cinque secondi sono la cadenza
/// consigliata: abbastanza fitta da non lasciare il gesto morto a lungo, abbastanza
/// rada da non pesare.
const HEALTH_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

/// Stato dei modificatori a un dato istante, fn compreso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModifierFlags {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
    pub fn_key: bool,
}

impl ModifierFlags {
    fn from_event_flags(flags: CGEventFlags) -> Self {
        Self {
            control: flags.contains(CGEventFlags::MaskControl),
            shift: flags.contains(CGEventFlags::MaskShift),
            alt: flags.contains(CGEventFlags::MaskAlternate),
            command: flags.contains(CGEventFlags::MaskCommand),
            fn_key: flags.contains(CGEventFlags::MaskSecondaryFn),
        }
    }

}

/// Quello che il tap riporta al resto dell'app.
#[derive(Clone, Copy, Debug)]
pub enum TapEvent {
    /// I modificatori sono cambiati: contiene lo stato completo, non il delta.
    Modifiers(ModifierFlags),
    /// Un tasto normale e stato premuto, con lo stato dei modificatori in quel
    /// momento. Serve a due cose: distinguere "fn tenuto per dettare" da "fn
    /// premuto come parte di fn+F1", e riallineare lo stato che teniamo con
    /// quello vero del sistema.
    KeyDown(ModifierFlags, u16),
    /// Il sistema ha sospeso il tap e lo abbiamo riacceso.
    ///
    /// Va detto a voce alta, non assorbito in silenzio: se la sospensione capita
    /// mentre l'utente tiene premuto fn, il rilascio non lo vedremo mai, e senza
    /// questo avviso la dettatura resterebbe aperta per sempre.
    Interrupted,
}

type TapHandler = Box<dyn Fn(TapEvent) + Send + Sync + 'static>;

struct TapContext {
    handler: TapHandler,
    /// Il tap va riabilitato a mano quando il sistema lo sospende per timeout.
    mach_port: Option<NonNull<CFMachPort>>,
}

unsafe impl Send for TapContext {}
unsafe impl Sync for TapContext {}

fn event_mask() -> CGEventMask {
    // flagsChanged descrive i modificatori. keyDown serve solo a sapere *che* un tasto
    // e stato premuto, per annullare il gesto: il tap e in sola lettura e non guarda
    // quale tasto sia, quindi non registra cosa scrive l'utente.
    (1u64 << CGEventType::FlagsChanged.0) | (1u64 << CGEventType::KeyDown.0)
}

unsafe extern "C-unwind" fn tap_callback(
    _proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let event_ptr = event.as_ptr();

    if user_info.is_null() {
        return event_ptr;
    }

    let context = unsafe { &*(user_info as *const TapContext) };

    // macOS sospende i tap troppo lenti o interrotti da input dell'utente. Se non lo
    // riattiviamo, il gesto smette di funzionare in silenzio finche l'app non riparte.
    if event_type == CGEventType::TapDisabledByTimeout
        || event_type == CGEventType::TapDisabledByUserInput
    {
        log_debug("event tap sospeso dal sistema, riattivazione");
        if let Some(port) = context.mach_port {
            unsafe { CGEvent::tap_enable(port.as_ref(), true) };
        }
        (context.handler)(TapEvent::Interrupted);
        return event_ptr;
    }

    // Segnale che il tap e vivo davvero. Il log parte solo la prima volta: dentro il
    // callback ogni operazione lenta viene pagata a ogni tasto premuto, e macOS
    // sospende i tap che non stanno al passo.
    if !TAP_RECEIVED_EVENT.swap(true, Ordering::SeqCst) {
        log_debug("event tap: primo evento ricevuto, il gesto e operativo");
    }

    match event_type {
        CGEventType::FlagsChanged => {
            let flags = unsafe { CGEvent::flags(Some(event.as_ref())) };
            (context.handler)(TapEvent::Modifiers(ModifierFlags::from_event_flags(flags)));
        }
        CGEventType::KeyDown => {
            let flags = unsafe { CGEvent::flags(Some(event.as_ref())) };
            let key = unsafe {
                CGEvent::integer_value_field(
                    Some(event.as_ref()),
                    objc2_core_graphics::CGEventField::KeyboardEventKeycode,
                )
            } as u16;
            (context.handler)(TapEvent::KeyDown(ModifierFlags::from_event_flags(flags), key));
        }
        _ => {}
    }

    event_ptr
}

/// Avvia il tap su un thread dedicato con la sua run loop.
///
/// Il thread e necessario: la run loop del main thread appartiene a Tauri, e bloccarla
/// significherebbe congelare l'interfaccia.
pub fn start(handler: TapHandler) -> Result<(), String> {
    if TAP_STARTED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    thread::Builder::new()
        .name("macos-event-tap".into())
        .spawn(move || {
            // Il contesto vive quanto il thread e viene passato al callback C come puntatore.
            let context = Box::new(TapContext {
                handler,
                mach_port: None,
            });
            let context_ptr = Box::into_raw(context);

            let tap = unsafe {
                CGEvent::tap_create(
                    CGEventTapLocation::SessionEventTap,
                    CGEventTapPlacement::HeadInsertEventTap,
                    CGEventTapOptions::ListenOnly,
                    event_mask(),
                    Some(tap_callback),
                    context_ptr as *mut c_void,
                )
            };

            let Some(tap) = tap else {
                unsafe { drop(Box::from_raw(context_ptr)) };
                TAP_STARTED.store(false, Ordering::SeqCst);
                let _ = ready_tx.send(Err(
                    "Permesso di accessibilita mancante: impossibile creare l'event tap.".into(),
                ));
                return;
            };

            // Il callback deve poter riabilitare il tap da solo dopo una sospensione.
            unsafe {
                (*context_ptr).mach_port = Some(NonNull::from(&*tap));
            }

            let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0);

            let Some(source) = source else {
                unsafe { drop(Box::from_raw(context_ptr)) };
                TAP_STARTED.store(false, Ordering::SeqCst);
                let _ = ready_tx.send(Err("Impossibile agganciare l'event tap alla run loop.".into()));
                return;
            };

            let run_loop = CFRunLoop::current().expect("run loop del thread dedicato");
            run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
            CGEvent::tap_enable(&tap, true);

            log_debug("event tap macOS avviato");
            let _ = ready_tx.send(Ok(()));

            // Controllo periodico di salute, sullo stesso thread della run loop perche
            // il tap non si puo spostare altrove.
            //
            // Un tap puo essere disabilitato dal sistema senza che il callback di
            // notifica arrivi: succede dopo una sospensione, un cambio utente o un
            // rallentamento momentaneo. Da fuori si vedrebbe solo un gesto che ha
            // smesso di funzionare, e l'unico rimedio sarebbe riavviare l'app.
            while TAP_STARTED.load(Ordering::SeqCst) {
                // La run loop lavora normalmente per tutto l'intervallo e restituisce
                // il controllo qui: nessun evento viene perso.
                CFRunLoop::run_in_mode(
                    unsafe { kCFRunLoopDefaultMode },
                    HEALTH_CHECK_INTERVAL.as_secs_f64(),
                    false,
                );

                if !CGEvent::tap_is_enabled(&tap) {
                    log_debug("event tap risultato spento durante il controllo: riattivo");
                    CGEvent::tap_enable(&tap, true);
                }
            }

            // Se la run loop termina il tap non serve piu.
            unsafe { drop(Box::from_raw(context_ptr)) };
            TAP_STARTED.store(false, Ordering::SeqCst);
            log_debug("event tap macOS terminato");
        })
        .map_err(|error| error.to_string())?;

    ready_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| "L'event tap non ha risposto entro il tempo previsto.".to_string())?
}

pub fn is_running() -> bool {
    TAP_STARTED.load(Ordering::SeqCst)
}

/// True solo dopo che il tap ha davvero visto passare un evento.
pub fn has_received_events() -> bool {
    TAP_RECEIVED_EVENT.load(Ordering::SeqCst)
}
