//! Stato dei permessi di sistema richiesti dalla dettatura su macOS.
//!
//! Servono due autorizzazioni distinte e l'utente le confonde di continuo:
//! - **Accessibilita**: per leggere i tasti globali e per simulare l'incolla.
//! - **Microfono**: per registrare.
//!
//! Nessuna delle due si puo concedere da codice. Quello che si puo fare, ed e quello
//! che serve all'onboarding, e sapere a che punto sono e portare l'utente nel pannello giusto.

use std::ffi::c_void;

use core_foundation::{
    base::TCFType,
    boolean::CFBoolean,
    dictionary::CFDictionary,
    string::{CFString, CFStringRef},
};
use serde::Serialize;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: *const objc2_foundation::NSString;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDRequestAccess(request: u32) -> bool;
}

/// kIOHIDRequestTypeListenEvent: leggere gli eventi di input senza modificarli.
const HID_REQUEST_LISTEN_EVENT: u32 = 1;
/// kIOHIDAccessTypeGranted
const HID_ACCESS_GRANTED: u32 = 0;
/// kIOHIDAccessTypeUnknown: mai chiesto.
const HID_ACCESS_UNKNOWN: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionState {
    /// Mai chiesto: la richiesta mostrera il dialogo di sistema.
    NotDetermined,
    Granted,
    /// Negato o bloccato da restrizioni: si risolve solo dalle Impostazioni di Sistema.
    Denied,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsSnapshot {
    pub accessibility: PermissionState,
    /// Permesso distinto dall'accessibilita e altrettanto necessario: senza,
    /// l'event tap viene creato ma non riceve un solo evento.
    pub input_monitoring: PermissionState,
    pub microphone: PermissionState,
    /// L'accessibilita concessa non garantisce che il tap sia partito: se l'utente la
    /// concede dopo l'avvio, il gesto resta fermo finche non lo si riavvia.
    pub key_listener_running: bool,
    /// Prova definitiva che il gesto e vivo: il tap ha visto passare almeno un evento.
    pub key_listener_receiving: bool,
}

/// Non mostra alcun dialogo: e sicuro chiamarla in un ciclo di polling.
pub fn accessibility_state() -> PermissionState {
    if unsafe { AXIsProcessTrusted() } {
        PermissionState::Granted
    } else {
        // L'API di sistema non distingue "mai chiesto" da "negato", e in pratica la
        // differenza non cambia cosa deve fare l'utente: aprire il pannello e attivarci.
        PermissionState::Denied
    }
}

/// Mostra il dialogo di sistema con il link alle Impostazioni, una volta sola per sessione.
pub fn request_accessibility() -> PermissionState {
    let options = CFDictionary::from_CFType_pairs(&[(
        unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) },
        CFBoolean::true_value(),
    )]);

    let trusted =
        unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef() as *const c_void) };

    if trusted {
        PermissionState::Granted
    } else {
        PermissionState::Denied
    }
}

/// Stato del Monitoraggio input, il permesso che serve davvero a un event tap in
/// sola lettura sui tasti. L'accessibilita da sola non basta, e la differenza non
/// e visibile da nessuna parte: il tap si crea e resta muto.
pub fn input_monitoring_state() -> PermissionState {
    match unsafe { IOHIDCheckAccess(HID_REQUEST_LISTEN_EVENT) } {
        HID_ACCESS_GRANTED => PermissionState::Granted,
        HID_ACCESS_UNKNOWN => PermissionState::NotDetermined,
        _ => PermissionState::Denied,
    }
}

/// Mostra il dialogo di sistema per il Monitoraggio input, se non e mai stato chiesto.
pub fn request_input_monitoring() -> PermissionState {
    unsafe { IOHIDRequestAccess(HID_REQUEST_LISTEN_EVENT) };
    input_monitoring_state()
}

pub fn microphone_state() -> PermissionState {
    use objc2::{class, msg_send};

    // AVAuthorizationStatus: 0 notDetermined, 1 restricted, 2 denied, 3 authorized.
    let status: i64 = unsafe {
        let class = class!(AVCaptureDevice);
        msg_send![class, authorizationStatusForMediaType: AVMediaTypeAudio]
    };

    match status {
        0 => PermissionState::NotDetermined,
        3 => PermissionState::Granted,
        _ => PermissionState::Denied,
    }
}

pub fn snapshot() -> PermissionsSnapshot {
    let accessibility = accessibility_state();

    PermissionsSnapshot {
        accessibility,
        input_monitoring: input_monitoring_state(),
        microphone: microphone_state(),
        // Verificato sul campo: senza accessibilita CGEventTapCreate riesce lo stesso e
        // restituisce un tap valido, che pero non ricevera mai un evento. Riportare
        // "attivo" solo perche il tap esiste farebbe dire all'app che va tutto bene
        // mentre il gesto non funziona.
        key_listener_running: input_monitoring_state() == PermissionState::Granted
            && crate::macos::event_tap::is_running(),
        key_listener_receiving: crate::macos::event_tap::has_received_events(),
    }
}

#[tauri::command]
pub fn get_permissions() -> PermissionsSnapshot {
    snapshot()
}

#[tauri::command]
pub fn request_accessibility_permission() -> PermissionState {
    request_accessibility()
}

#[tauri::command]
pub fn request_input_monitoring_permission() -> PermissionState {
    request_input_monitoring()
}

/// Apre direttamente la voce giusta delle Impostazioni di Sistema: senza questo l'utente
/// deve cercare a mano fra decine di pannelli, ed e li che si perde l'onboarding.
#[tauri::command]
pub fn open_privacy_settings(pane: String) -> Result<(), String> {
    let anchor = match pane.as_str() {
        "microphone" => "Privacy_Microphone",
        "inputMonitoring" => "Privacy_ListenEvent",
        _ => "Privacy_Accessibility",
    };

    std::process::Command::new("open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{anchor}"
        ))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
