//! Il gesto: fn tenuto premuto significa "sto dettando".
//!
//! Traduce gli eventi grezzi del tap in tre soli messaggi per il coordinatore.
//! Non tiene stato della dettatura, tiene solo lo stato del tasto, e anche
//! quello lo riallinea di continuo con la verita del sistema.
//!
//! Il motivo di tanta prudenza sta in un guasto reale, documentato, di
//! Wispr Flow: un modificatore era rimasto incastrato nella loro tabella
//! interna, e da quel momento ogni pressione della barra spaziatrice veniva
//! interpretata come la scorciatoia e soppressa. Centoquarantacinque spazi
//! mangiati in dieci minuti. Un errore di stato su questo strato non peggiora
//! l'app, rende inutilizzabile la tastiera.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;

use crate::{
    coordinator::{self, Command},
    logger::log_debug,
    macos::event_tap::{self, ModifierFlags, TapEvent},
};

/// Ultimo stato noto del tasto fn. Serve solo a emettere le transizioni: macOS
/// manda piu eventi di cambio flag per la stessa pressione fisica, e senza
/// questo filtro il coordinatore riceverebbe pressioni ripetute inesistenti.
static FN_DOWN: AtomicBool = AtomicBool::new(false);

/// Codice fisico del tasto V. Il codice e non il carattere: alcuni layout
/// rimappano i tasti quando Command e premuto.
const KEY_CODE_V: u16 = 0x09;

fn set_fn_state(down: bool) -> bool {
    FN_DOWN.swap(down, Ordering::SeqCst) != down
}

/// Vero se insieme a fn c'e un altro modificatore: allora l'utente sta
/// componendo una combinazione di sistema, non dettando.
fn has_other_modifier(flags: &ModifierFlags) -> bool {
    flags.control || flags.shift || flags.alt || flags.command
}

pub fn start(_app: &AppHandle) -> Result<(), String> {
    event_tap::start(Box::new(move |event| match event {
        TapEvent::Modifiers(flags) => {
            let fn_down = flags.fn_key;

            // fn insieme a un altro modificatore non e mai una dettatura.
            if fn_down && has_other_modifier(&flags) {
                if FN_DOWN.swap(false, Ordering::SeqCst) {
                    coordinator::send(Command::Cancel("fn con un altro modificatore"));
                }
                return;
            }

            if set_fn_state(fn_down) {
                coordinator::send(if fn_down {
                    Command::GestureDown
                } else {
                    Command::GestureUp
                });
            }
        }

        TapEvent::KeyDown(flags, key_code) => {
            // Ctrl+Cmd+V rimette l'ultima dettatura dove sta il cursore adesso.
            // E' la stessa combinazione che usa Wispr Flow, e serve al caso piu
            // frustrante: il testo e stato inserito, ma con il cursore nel posto
            // sbagliato, e senza questa scorciatoia l'unico rimedio e aprire le
            // impostazioni e ripescarlo a mano dalla cronologia.
            if key_code == KEY_CODE_V && flags.command && flags.control {
                coordinator::send(Command::PasteLast);
                return;
            }

            // Riallineamento. Se il sistema dice che fn non e premuto mentre noi
            // pensiamo di si, abbiamo perso il rilascio: capita quando il tap
            // viene sospeso a meta gesto. Senza questo controllo la dettatura
            // resterebbe aperta per sempre, e l'unico rimedio sarebbe riavviare.
            if !flags.fn_key && FN_DOWN.swap(false, Ordering::SeqCst) {
                log_debug("gesto: rilascio di fn perso, stato riallineato");
                coordinator::send(Command::GestureUp);
                return;
            }

            // fn tenuto piu un tasto normale e una combinazione, non una
            // dettatura: fn+F1 per la luminosita, fn+backspace per cancellare.
            if flags.fn_key && FN_DOWN.load(Ordering::SeqCst) {
                coordinator::send(Command::Cancel("fn premuto insieme a un tasto"));
            }
        }

        TapEvent::Interrupted => {
            // Il tap e stato sospeso e riacceso. Se stavamo dettando, il rilascio
            // di fn e caduto nel buco: lo sintetizziamo noi. Senza questo la
            // dettatura resta aperta e l'unico rimedio e riavviare l'app, che e
            // esattamente il tipo di guasto che questa riscrittura deve togliere.
            if FN_DOWN.swap(false, Ordering::SeqCst) {
                log_debug("gesto: tap sospeso durante la dettatura, chiudo il gesto");
                coordinator::send(Command::GestureUp);
            }
        }
    }))
}

/// Vero solo dopo che il tap ha davvero visto passare un evento: distingue
/// "in ascolto" da "in ascolto ma il permesso non e mai arrivato".
pub fn is_receiving() -> bool {
    event_tap::has_received_events()
}

pub fn is_running() -> bool {
    event_tap::is_running()
}
