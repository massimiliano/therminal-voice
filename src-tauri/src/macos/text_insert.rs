//! Lettura del contesto dall'API di Accessibilita.
//!
//! Qui si legge soltanto. La scrittura diretta nel campo a fuoco, con
//! `AXUIElementSetAttributeValue` su `AXSelectedText`, e stata implementata, provata e
//! rimossa: in VS Code, Google Docs e Pages la chiamata **riesce senza inserire nulla**,
//! e un fallimento che non restituisce errore non lascia modo di ripiegare su altro.
//! L'inserimento vive in `paste.rs` e passa dagli appunti, come fanno VoiceInk e
//! Wispr Flow.
//!
//! Sapere quale app e in primo piano resta utile: serve al log per diagnosticare gli
//! incolla che non riescono, e servira ad adattare il tono del testo all'applicazione.

use std::ffi::c_void;

use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::CFString,
};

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

/// Nome dell'app in primo piano, per capire dove e finito il testo.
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

    unsafe { CFType::wrap_under_create_rule(title) }
        .downcast::<CFString>()
        .map(|value| value.to_string())
}
