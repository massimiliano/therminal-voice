//! Inserimento del testo dettato nell'app attiva, senza passare dagli appunti.
//!
//! La strada classica (metti negli appunti, simula Cmd+V, rimetti a posto) funziona
//! quasi ovunque ma ha tre difetti che si sentono nell'uso quotidiano: sovrascrive gli
//! appunti dell'utente per qualche centinaio di millisecondi, dipende da una simulazione
//! di tasti che alcune app intercettano, e va a tempo, quindi ogni tanto ripristina
//! troppo presto o troppo tardi.
//!
//! L'API di Accessibilita consente di scrivere direttamente nel campo a fuoco. Non
//! funziona ovunque (le app che disegnano da sole il proprio testo non espongono un
//! elemento scrivibile), quindi resta il ritorno all'incolla simulato.

use std::ffi::c_void;

use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::CFString,
};

use crate::logger::log_debug;

type AXUIElementRef = *mut c_void;
type AXError = i32;

const AX_ERROR_SUCCESS: AXError = 0;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFTypeRef,
        value: CFTypeRef,
    ) -> AXError;
    fn AXUIElementIsAttributeSettable(
        element: AXUIElementRef,
        attribute: CFTypeRef,
        settable: *mut bool,
    ) -> AXError;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
}

fn copy_attribute(element: AXUIElementRef, attribute: &str) -> Option<CFTypeRef> {
    let key = CFString::new(attribute);
    let mut value: CFTypeRef = std::ptr::null();

    let status = unsafe {
        AXUIElementCopyAttributeValue(element, key.as_CFTypeRef(), &mut value as *mut CFTypeRef)
    };

    if status == AX_ERROR_SUCCESS && !value.is_null() {
        Some(value)
    } else {
        None
    }
}

/// Elemento che ha il fuoco di tastiera in questo momento, in qualunque app.
fn focused_element() -> Option<AXUIElementRef> {
    let system_wide = unsafe { AXUIElementCreateSystemWide() };

    if system_wide.is_null() {
        return None;
    }

    let focused_application = copy_attribute(system_wide, "AXFocusedApplication");
    unsafe { CFRelease(system_wide as CFTypeRef) };
    let focused_application = focused_application?;

    let focused = copy_attribute(focused_application as AXUIElementRef, "AXFocusedUIElement");
    unsafe { CFRelease(focused_application) };

    focused.map(|element| element as AXUIElementRef)
}

fn is_settable(element: AXUIElementRef, attribute: &str) -> bool {
    let key = CFString::new(attribute);
    let mut settable = false;

    let status =
        unsafe { AXUIElementIsAttributeSettable(element, key.as_CFTypeRef(), &mut settable) };

    status == AX_ERROR_SUCCESS && settable
}

/// Prova a scrivere il testo nel campo a fuoco.
///
/// Ritorna `false` quando l'app in primo piano non espone un campo scrivibile: in quel
/// caso il chiamante deve ripiegare sull'incolla simulato, non riprovare.
pub fn insert_into_focused_element(text: &str) -> bool {
    let Some(element) = focused_element() else {
        log_debug("inserimento AX: nessun elemento a fuoco");
        return false;
    };

    // Il nome dell'app finisce nel log perche la compatibilita dell'inserimento diretto
    // varia da app ad app: senza sapere dove e successo, un fallimento non e diagnosticabile.
    if let Some(app_name) = frontmost_application_name() {
        log_debug(format!("inserimento AX: app in primo piano {app_name}"));
    }

    // Scrivere su AXSelectedText sostituisce la selezione corrente, o inserisce al
    // cursore se non c'e selezione: e esattamente il comportamento di un incolla.
    let settable = is_settable(element, "AXSelectedText");

    if !settable {
        log_debug("inserimento AX: il campo a fuoco non accetta scrittura diretta");
        unsafe { CFRelease(element as CFTypeRef) };
        return false;
    }

    let value = CFString::new(text);
    let status = unsafe {
        AXUIElementSetAttributeValue(
            element,
            CFString::new("AXSelectedText").as_CFTypeRef(),
            value.as_CFTypeRef(),
        )
    };

    unsafe { CFRelease(element as CFTypeRef) };

    if status == AX_ERROR_SUCCESS {
        log_debug("inserimento AX riuscito");
        true
    } else {
        log_debug(format!("inserimento AX fallito con codice {status}"));
        false
    }
}

/// Nome dell'app in primo piano, per adattare il testo al contesto.
pub fn frontmost_application_name() -> Option<String> {
    let system_wide = unsafe { AXUIElementCreateSystemWide() };

    if system_wide.is_null() {
        return None;
    }

    let focused_application = copy_attribute(system_wide, "AXFocusedApplication");
    unsafe { CFRelease(system_wide as CFTypeRef) };
    let focused_application = focused_application?;

    let title = copy_attribute(focused_application as AXUIElementRef, "AXTitle");
    unsafe { CFRelease(focused_application) };

    let title = title?;
    let name = unsafe { CFType::wrap_under_create_rule(title) }
        .downcast::<CFString>()
        .map(|value| value.to_string());

    name
}
