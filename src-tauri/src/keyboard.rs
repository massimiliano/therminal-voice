use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[cfg(target_os = "windows")]
use std::thread;

#[cfg(target_os = "windows")]
use rdev::{listen, Event, EventType, Key};
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Listener, Runtime};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::logger::log_debug;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsChangedPayload {
    pub start_shortcut: String,
    pub stop_shortcut: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModifierShortcut {
    control: bool,
    shift: bool,
    alt: bool,
    super_key: bool,
    /// Solo macOS: il tasto fn, che e il gesto di dettatura piu naturale sui portatili Apple.
    fn_key: bool,
}

impl ModifierShortcut {
    fn count(self) -> usize {
        usize::from(self.control)
            + usize::from(self.shift)
            + usize::from(self.alt)
            + usize::from(self.super_key)
            + usize::from(self.fn_key)
    }

    /// fn da solo basta: non collide con nulla perche il tap resta in sola lettura e
    /// le combinazioni fn+tasto vengono annullate appena arriva il secondo tasto.
    /// Gli altri modificatori da soli no: Shift o Cmd premuti mentre scrivi
    /// farebbero partire una dettatura a ogni maiuscola.
    fn is_usable_alone(self) -> bool {
        self.fn_key && self.count() == 1
    }

    fn matches_pressed(self, pressed: &PressedModifiers) -> bool {
        self.control == pressed.control
            && self.shift == pressed.shift
            && self.alt == pressed.alt
            && self.super_key == pressed.super_key
            && self.fn_key == pressed.fn_key
    }

    fn display(self) -> String {
        let mut parts = Vec::new();

        if self.fn_key {
            parts.push("fn");
        }
        if self.control {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.super_key {
            parts.push(if cfg!(target_os = "macos") { "Cmd" } else { "Win" });
        }

        parts.join("+")
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct PressedModifiers {
    control: bool,
    shift: bool,
    alt: bool,
    super_key: bool,
    fn_key: bool,
}

#[cfg(target_os = "macos")]
impl PressedModifiers {
    fn is_empty(self) -> bool {
        !self.control && !self.shift && !self.alt && !self.super_key && !self.fn_key
    }
}

impl PressedModifiers {
    #[cfg(target_os = "windows")]
    fn update(&mut self, key: Key, is_pressed: bool) -> bool {
        match key {
            Key::ControlLeft | Key::ControlRight => {
                self.control = is_pressed;
                true
            }
            Key::ShiftLeft | Key::ShiftRight => {
                self.shift = is_pressed;
                true
            }
            Key::Alt | Key::AltGr => {
                self.alt = is_pressed;
                true
            }
            Key::MetaLeft | Key::MetaRight => {
                self.super_key = is_pressed;
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone)]
pub(crate) enum ShortcutConfig {
    Global(Shortcut),
    ModifierOnly(ModifierShortcut),
}

pub(crate) struct ShortcutBindings {
    start: ShortcutConfig,
    stop: ShortcutConfig,
    hold_mode: bool,
}

#[derive(Default)]
pub struct ShortcutRegistration {
    start_global: Mutex<Option<Shortcut>>,
    stop_global: Mutex<Option<Shortcut>>,
    start_modifier_only: Mutex<Option<ModifierShortcut>>,
    stop_modifier_only: Mutex<Option<ModifierShortcut>>,
    is_recording: AtomicBool,
    modifier_listener_started: AtomicBool,
    hold_mode: AtomicBool,
}

fn emit_recording_start<R: Runtime>(app: &AppHandle<R>, registration: &ShortcutRegistration) {
    if !registration.is_recording.swap(true, Ordering::SeqCst) {
        let _ = app.emit("recording-start", ());
        log_debug("emitted recording-start");
    }
}

fn emit_recording_stop<R: Runtime>(app: &AppHandle<R>, registration: &ShortcutRegistration) {
    if registration.is_recording.swap(false, Ordering::SeqCst) {
        let _ = app.emit("recording-stop", ());
        log_debug("emitted recording-stop");
    }
}

fn default_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyR)
}

pub fn fallback_shortcuts() -> ShortcutBindings {
    let shortcut = default_shortcut();
    ShortcutBindings {
        start: ShortcutConfig::Global(shortcut.clone()),
        stop: ShortcutConfig::Global(shortcut),
        hold_mode: true,
    }
}

fn normalize_shortcut_string(value: &str) -> String {
    value
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|token| token.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("+")
}

fn map_trigger_key(value: &str) -> Option<Code> {
    match value {
        "a" => Some(Code::KeyA),
        "b" => Some(Code::KeyB),
        "c" => Some(Code::KeyC),
        "d" => Some(Code::KeyD),
        "e" => Some(Code::KeyE),
        "f" => Some(Code::KeyF),
        "g" => Some(Code::KeyG),
        "h" => Some(Code::KeyH),
        "i" => Some(Code::KeyI),
        "j" => Some(Code::KeyJ),
        "k" => Some(Code::KeyK),
        "l" => Some(Code::KeyL),
        "m" => Some(Code::KeyM),
        "n" => Some(Code::KeyN),
        "o" => Some(Code::KeyO),
        "p" => Some(Code::KeyP),
        "q" => Some(Code::KeyQ),
        "r" => Some(Code::KeyR),
        "s" => Some(Code::KeyS),
        "t" => Some(Code::KeyT),
        "u" => Some(Code::KeyU),
        "v" => Some(Code::KeyV),
        "w" => Some(Code::KeyW),
        "x" => Some(Code::KeyX),
        "y" => Some(Code::KeyY),
        "z" => Some(Code::KeyZ),
        "0" => Some(Code::Digit0),
        "1" => Some(Code::Digit1),
        "2" => Some(Code::Digit2),
        "3" => Some(Code::Digit3),
        "4" => Some(Code::Digit4),
        "5" => Some(Code::Digit5),
        "6" => Some(Code::Digit6),
        "7" => Some(Code::Digit7),
        "8" => Some(Code::Digit8),
        "9" => Some(Code::Digit9),
        "space" => Some(Code::Space),
        "f1" => Some(Code::F1),
        "f2" => Some(Code::F2),
        "f3" => Some(Code::F3),
        "f4" => Some(Code::F4),
        "f5" => Some(Code::F5),
        "f6" => Some(Code::F6),
        "f7" => Some(Code::F7),
        "f8" => Some(Code::F8),
        "f9" => Some(Code::F9),
        "f10" => Some(Code::F10),
        "f11" => Some(Code::F11),
        "f12" => Some(Code::F12),
        _ => None,
    }
}

fn parse_modifier_token(modifier_shortcut: &mut ModifierShortcut, token: &str) -> bool {
    match token {
        "ctrl" | "control" => {
            modifier_shortcut.control = true;
            true
        }
        "shift" => {
            modifier_shortcut.shift = true;
            true
        }
        "alt" | "option" => {
            modifier_shortcut.alt = true;
            true
        }
        "win" | "meta" | "super" | "cmd" | "command" => {
            modifier_shortcut.super_key = true;
            true
        }
        "fn" | "function" => {
            modifier_shortcut.fn_key = true;
            true
        }
        _ => false,
    }
}

pub fn shortcut_from_string(value: &str) -> ShortcutConfig {
    log_debug(format!("parsing shortcut string: {value}"));
    let tokens = value
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|token| token.to_ascii_lowercase())
        .collect::<Vec<_>>();

    if tokens.is_empty() {
        log_debug("shortcut tokens empty, using default shortcut");
        return fallback_shortcuts().start;
    }

    let mut modifiers = Modifiers::empty();
    let mut modifier_shortcut = ModifierShortcut::default();
    let mut trigger = None;

    for token in &tokens {
        if parse_modifier_token(&mut modifier_shortcut, token) {
            match token.as_str() {
                "ctrl" | "control" => modifiers |= Modifiers::CONTROL,
                "shift" => modifiers |= Modifiers::SHIFT,
                "alt" | "option" => modifiers |= Modifiers::ALT,
                "win" | "meta" | "super" | "cmd" | "command" => modifiers |= Modifiers::SUPER,
                // fn non esiste per il registrar di scorciatoie del sistema: passa
                // solo dall'event tap, quindi non contribuisce ai Modifiers.
                _ => {}
            }
            continue;
        }

        trigger = map_trigger_key(token);
    }

    // fn combinato con un tasto normale non e registrabile come scorciatoia globale:
    // il sistema non espone fn al registrar. Va trattato come modifier-only.
    if modifier_shortcut.fn_key && trigger.is_some() {
        log_debug("fn con tasto normale non e registrabile, uso la scorciatoia predefinita");
        return fallback_shortcuts().start;
    }

    if let Some(trigger) = trigger {
        if modifiers.is_empty() {
            log_debug("shortcut parsed without modifiers");
            ShortcutConfig::Global(Shortcut::new(None, trigger))
        } else {
            log_debug("shortcut parsed with modifiers");
            ShortcutConfig::Global(Shortcut::new(Some(modifiers), trigger))
        }
    } else if modifier_shortcut.count() >= 2 || modifier_shortcut.is_usable_alone() {
        log_debug(format!(
            "modifier-only shortcut accepted via low-level listener: {}",
            modifier_shortcut.display()
        ));
        ShortcutConfig::ModifierOnly(modifier_shortcut)
    } else {
        log_debug("modifier-only shortcut requires at least two modifiers, using default shortcut");
        fallback_shortcuts().start
    }
}

pub fn shortcuts_from_strings(start: &str, stop: &str) -> ShortcutBindings {
    let hold_mode = normalize_shortcut_string(start) == normalize_shortcut_string(stop);

    ShortcutBindings {
        start: shortcut_from_string(start),
        stop: shortcut_from_string(stop),
        hold_mode,
    }
}

#[cfg(target_os = "windows")]
fn emit_modifier_hold_state<R: Runtime>(
    app: &AppHandle<R>,
    registration: &ShortcutRegistration,
    pressed: bool,
) {
    if pressed {
        log_debug("modifier-only shortcut pressed");
        emit_recording_start(app, registration);
    } else {
        log_debug("modifier-only shortcut released");
        emit_recording_stop(app, registration);
    }
}

#[cfg(target_os = "windows")]
fn start_modifier_shortcut_listener<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
) {
    if registration
        .modifier_listener_started
        .swap(true, Ordering::SeqCst)
    {
        return;
    }

    let app_handle = app.clone();
    thread::spawn(move || {
        log_debug("starting low-level modifier shortcut listener");
        let pressed = Mutex::new(PressedModifiers::default());

        if let Err(error) = listen(move |event: Event| {
            let Ok(mut pressed_modifiers) = pressed.lock() else {
                return;
            };

            let hold_mode = registration.hold_mode.load(Ordering::SeqCst);
            let start_modifier = registration
                .start_modifier_only
                .lock()
                .ok()
                .and_then(|shortcut| *shortcut);
            let stop_modifier = registration
                .stop_modifier_only
                .lock()
                .ok()
                .and_then(|shortcut| *shortcut);

            match event.event_type {
                EventType::KeyPress(key) => {
                    if !pressed_modifiers.update(key, true) {
                        return;
                    }

                    if hold_mode {
                        let Some(current_modifier) = start_modifier else {
                            return;
                        };

                        if current_modifier.matches_pressed(&pressed_modifiers) {
                            emit_modifier_hold_state(&app_handle, &registration, true);
                        }
                        return;
                    }

                    if start_modifier.is_some_and(|shortcut| shortcut.matches_pressed(&pressed_modifiers))
                    {
                        log_debug("modifier-only start shortcut pressed");
                        emit_recording_start(&app_handle, &registration);
                    }

                    if stop_modifier.is_some_and(|shortcut| shortcut.matches_pressed(&pressed_modifiers))
                    {
                        log_debug("modifier-only stop shortcut pressed");
                        emit_recording_stop(&app_handle, &registration);
                    }
                }
                EventType::KeyRelease(key) => {
                    if hold_mode {
                        let Some(current_modifier) = start_modifier else {
                            return;
                        };
                        let was_matching = current_modifier.matches_pressed(&pressed_modifiers);

                        if !pressed_modifiers.update(key, false) {
                            return;
                        }

                        if was_matching && !current_modifier.matches_pressed(&pressed_modifiers) {
                            emit_modifier_hold_state(&app_handle, &registration, false);
                        }
                        return;
                    }

                    let _ = pressed_modifiers.update(key, false);
                }
                _ => {}
            }
        }) {
            log_debug(format!(
                "low-level modifier shortcut listener failed: {:?}",
                error
            ));
        }
    });
}

#[cfg(target_os = "macos")]
fn emit_recording_cancel<R: Runtime>(app: &AppHandle<R>, registration: &ShortcutRegistration) {
    if registration.is_recording.swap(false, Ordering::SeqCst) {
        let _ = app.emit("recording-cancel", ());
        log_debug("emitted recording-cancel");
    }
}

#[cfg(target_os = "macos")]
fn start_modifier_shortcut_listener<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
) {
    use crate::macos::event_tap::{self, TapEvent};

    if registration
        .modifier_listener_started
        .swap(true, Ordering::SeqCst)
    {
        return;
    }

    let app_handle = app.clone();
    let listener_registration = registration.clone();

    let result = event_tap::start(Box::new(move |event| {
        let registration = &listener_registration;
        let hold_mode = registration.hold_mode.load(Ordering::SeqCst);
        let start_modifier = registration
            .start_modifier_only
            .lock()
            .ok()
            .and_then(|shortcut| *shortcut);
        let stop_modifier = registration
            .stop_modifier_only
            .lock()
            .ok()
            .and_then(|shortcut| *shortcut);

        match event {
            // Un tasto normale premuto durante la tenuta significa che l'utente sta
            // facendo una combinazione (fn+F1, fn+backspace), non dettando.
            TapEvent::KeyDown => {
                if hold_mode && registration.is_recording.load(Ordering::SeqCst) {
                    emit_recording_cancel(&app_handle, &registration);
                }
            }
            TapEvent::Modifiers(flags) => {
                log_debug(format!(
                    "modificatori: ctrl={} shift={} alt={} cmd={} fn={}",
                    flags.control, flags.shift, flags.alt, flags.command, flags.fn_key
                ));
                let pressed = PressedModifiers {
                    control: flags.control,
                    shift: flags.shift,
                    alt: flags.alt,
                    super_key: flags.command,
                    fn_key: flags.fn_key,
                };

                if hold_mode {
                    let Some(current) = start_modifier else {
                        return;
                    };

                    if current.matches_pressed(&pressed) {
                        emit_recording_start(&app_handle, &registration);
                    } else if registration.is_recording.load(Ordering::SeqCst) {
                        emit_recording_stop(&app_handle, &registration);
                    }

                    return;
                }

                // Con avvio e stop distinti l'attivazione avviene sulla pressione, e
                // il rilascio completo dei modificatori riarma il gesto successivo.
                if pressed.is_empty() {
                    return;
                }

                if start_modifier.is_some_and(|shortcut| shortcut.matches_pressed(&pressed)) {
                    emit_recording_start(&app_handle, &registration);
                }

                if stop_modifier.is_some_and(|shortcut| shortcut.matches_pressed(&pressed)) {
                    emit_recording_stop(&app_handle, &registration);
                }
            }
        }
    }));

    match result {
        Ok(()) => log_debug("listener modificatori macOS attivo"),
        Err(error) => {
            log_debug(format!("listener modificatori macOS non avviato: {error}"));
            // Riarmiamo il flag: appena l'utente concede l'accessibilita si puo ritentare
            // senza riavviare l'app.
            registration
                .modifier_listener_started
                .store(false, Ordering::SeqCst);
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn start_modifier_shortcut_listener<R: Runtime>(
    _app: &AppHandle<R>,
    _registration: Arc<ShortcutRegistration>,
) {
}

/// Riprova ad agganciare il listener di basso livello.
///
/// Serve dopo che l'utente concede l'accessibilita: il permesso non e retroattivo sui
/// tap gia falliti, e senza questo l'unico modo per far ripartire il gesto e riavviare l'app.
pub fn retry_modifier_listener<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
) {
    start_modifier_shortcut_listener(app, registration);
}

pub fn register_shortcut_listener<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
) {
    start_modifier_shortcut_listener(app, registration.clone());

    let app_handle = app.clone();
    let registration_handle = registration.clone();

    app.listen("shortcuts-changed", move |event| {
        let payload = serde_json::from_str::<ShortcutsChangedPayload>(event.payload()).ok();

        if let Some(payload) = payload {
            log_debug(format!(
                "shortcuts-changed received: start={} stop={}",
                payload.start_shortcut, payload.stop_shortcut
            ));
            let shortcuts = shortcuts_from_strings(&payload.start_shortcut, &payload.stop_shortcut);
            if let Err(error) =
                register_shortcuts(&app_handle, registration_handle.clone(), shortcuts)
            {
                eprintln!("shortcut update failed: {error}");
                log_debug(format!("shortcut update failed: {error}"));
                let _ = register_shortcuts(
                    &app_handle,
                    registration_handle.clone(),
                    fallback_shortcuts(),
                );
                log_debug("fallback shortcut registration attempted after update failure");
            }
        }
    });
}

fn register_binding<R: Runtime>(
    app: &AppHandle<R>,
    registration: &ShortcutRegistration,
    shortcut: ShortcutConfig,
    is_start: bool,
) -> Result<(), String> {
    match shortcut {
        ShortcutConfig::Global(shortcut) => {
            app.global_shortcut()
                .register(shortcut.clone())
                .map_err(|error| {
                    log_debug(format!("shortcut register failed: {error}"));
                    error.to_string()
                })?;

            let slot = if is_start {
                &registration.start_global
            } else {
                &registration.stop_global
            };
            *slot.lock().map_err(|_| "Shortcut lock poisoned".to_string())? = Some(shortcut);

            log_debug(if is_start {
                "start shortcut registered successfully"
            } else {
                "stop shortcut registered successfully"
            });
        }
        ShortcutConfig::ModifierOnly(shortcut) => {
            let slot = if is_start {
                &registration.start_modifier_only
            } else {
                &registration.stop_modifier_only
            };
            *slot.lock().map_err(|_| "Shortcut lock poisoned".to_string())? = Some(shortcut);

            log_debug(format!(
                "{} modifier-only shortcut registered via low-level listener: {}",
                if is_start { "start" } else { "stop" },
                shortcut.display()
            ));
        }
    }

    Ok(())
}

pub fn register_shortcuts<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
    shortcuts: ShortcutBindings,
) -> Result<(), String> {
    log_debug("register_shortcuts called");

    if let Some(current) = registration
        .start_global
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())?
        .take()
    {
        log_debug("unregistering previous start shortcut");
        let _ = app.global_shortcut().unregister(current);
    }

    if let Some(current) = registration
        .stop_global
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())?
        .take()
    {
        log_debug("unregistering previous stop shortcut");
        let _ = app.global_shortcut().unregister(current);
    }

    *registration
        .start_modifier_only
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())? = None;
    *registration
        .stop_modifier_only
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())? = None;
    registration.is_recording.store(false, Ordering::SeqCst);
    registration
        .hold_mode
        .store(shortcuts.hold_mode, Ordering::SeqCst);

    register_binding(
        app,
        &registration,
        shortcuts.start.clone(),
        true,
    )?;

    if !shortcuts.hold_mode {
        register_binding(app, &registration, shortcuts.stop, false)?;
    }

    Ok(())
}

pub fn attach_shortcut_handler<R: Runtime>(
    app: &AppHandle<R>,
    registration: Arc<ShortcutRegistration>,
    shortcut: &Shortcut,
    state: ShortcutState,
) {
    log_debug("global shortcut handler fired");
    let hold_mode = registration.hold_mode.load(Ordering::SeqCst);
    let start_shortcut = registration
        .start_global
        .lock()
        .ok()
        .and_then(|shortcut| shortcut.clone());

    if let Some(current) = start_shortcut {
        if current.id == shortcut.id {
            if hold_mode {
                match state {
                    ShortcutState::Pressed => {
                        log_debug("hold shortcut pressed");
                        emit_recording_start(app, &registration);
                    }
                    ShortcutState::Released => {
                        log_debug("hold shortcut released");
                        emit_recording_stop(app, &registration);
                    }
                }
            } else if matches!(state, ShortcutState::Pressed) {
                log_debug("start shortcut pressed");
                emit_recording_start(app, &registration);
            }

            return;
        }
    }

    if hold_mode {
        log_debug("shortcut handler ignored event for non-current shortcut id");
        return;
    }

    let stop_shortcut = registration
        .stop_global
        .lock()
        .ok()
        .and_then(|shortcut| shortcut.clone());

    if let Some(current) = stop_shortcut {
        if current.id == shortcut.id {
            if matches!(state, ShortcutState::Pressed) {
                log_debug("stop shortcut pressed");
                emit_recording_stop(app, &registration);
            }
        } else {
            log_debug("shortcut handler ignored event for non-current shortcut id");
        }
    } else {
        log_debug("shortcut handler fired but no stop shortcut is registered");
    }
}
