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

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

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

/// Da quando fn e giu. Serve a distinguere una combinazione, dove i due tasti
/// arrivano insieme, da un modificatore sfiorato a meta frase.
static FN_DOWN_SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// Codice fisico del tasto V. Il codice e non il carattere: alcuni layout
/// rimappano i tasti quando Command e premuto.
const KEY_CODE_V: u16 = 0x09;

/// Entro questo tempo dalla pressione di fn, un altro modificatore fa parte di
/// una combinazione di sistema. Oltre, e un dito che ha sfiorato un tasto
/// mentre si stava dettando.
///
/// Il numero viene dal log di quattro mesi d'uso. Su 51 dettature annullate da
/// "fn con un altro modificatore", 25 lo erano entro tre decimi di secondo dalla
/// pressione: combinazioni vere. Ma 22 lo erano dopo piu di un secondo di
/// registrazione, 9 dopo piu di cinque, le due piu lunghe a 28 e 31 secondi: li
/// qualcuno stava parlando, e ha perso tutto per aver toccato Shift.
const CHORD_WINDOW: Duration = Duration::from_millis(400);

/// Cosa dire al coordinatore dopo un cambio dei modificatori.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Nothing,
    Down,
    Up,
    Cancel,
    /// Un modificatore e arrivato a dettatura avviata e viene lasciato passare.
    /// Distinto da `Nothing` solo perche vale una riga nel log: e il caso che
    /// prima costava la frase.
    Ignored,
}

/// La regola, senza stato e senza orologio: si prova da sola.
///
/// `held_for` e da quanto fn risulta premuto, `None` se non lo e. Restituisce il
/// nuovo stato di fn e cosa fare.
fn judge(flags: &ModifierFlags, held_for: Option<Duration>) -> (bool, Verdict) {
    let was_down = held_for.is_some();
    let other = flags.control || flags.shift || flags.alt || flags.command;

    if flags.fn_key && other {
        return match held_for {
            // fn arriva sopra un modificatore gia premuto: e una combinazione
            // dal primo istante, la dettatura non comincia nemmeno.
            None => (false, Verdict::Nothing),
            Some(held) if held < CHORD_WINDOW => (false, Verdict::Cancel),
            // Si stava gia dettando. Un modificatore da solo non fa niente:
            // se dietro arriva un tasto vero, quello annulla, ed e giusto.
            Some(_) => (true, Verdict::Ignored),
        };
    }

    match (was_down, flags.fn_key) {
        (false, true) => (true, Verdict::Down),
        (true, false) => (false, Verdict::Up),
        _ => (flags.fn_key, Verdict::Nothing),
    }
}

fn held_for() -> Option<Duration> {
    if !FN_DOWN.load(Ordering::SeqCst) {
        return None;
    }

    // Se il momento non si riesce a leggere si risponde "da molto": l'errore
    // prudente e non buttare via una dettatura.
    Some(
        FN_DOWN_SINCE
            .lock()
            .ok()
            .and_then(|since| *since)
            .map(|since| since.elapsed())
            .unwrap_or(Duration::MAX),
    )
}

fn set_fn_down(down: bool) -> bool {
    let changed = FN_DOWN.swap(down, Ordering::SeqCst) != down;

    if changed {
        if let Ok(mut since) = FN_DOWN_SINCE.lock() {
            *since = down.then(Instant::now);
        }
    }

    changed
}

pub fn start(_app: &AppHandle) -> Result<(), String> {
    event_tap::start(Box::new(move |event| match event {
        TapEvent::Modifiers(flags) => {
            let (down, verdict) = judge(&flags, held_for());
            set_fn_down(down);

            match verdict {
                Verdict::Down => coordinator::send(Command::GestureDown),
                Verdict::Up => coordinator::send(Command::GestureUp),
                Verdict::Cancel => {
                    coordinator::send(Command::Cancel("fn con un altro modificatore"))
                }
                Verdict::Ignored => {
                    log_debug("gesto: modificatore premuto a dettatura avviata, ignorato")
                }
                Verdict::Nothing => {}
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
            if !flags.fn_key && set_fn_down(false) {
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
            if set_fn_down(false) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(fn_key: bool, shift: bool) -> ModifierFlags {
        ModifierFlags {
            fn_key,
            shift,
            ..ModifierFlags::default()
        }
    }

    const POCO: Duration = Duration::from_millis(120);
    const TANTO: Duration = Duration::from_secs(8);

    #[test]
    fn fn_da_solo_apre_e_chiude_la_dettatura() {
        assert_eq!(judge(&flags(true, false), None), (true, Verdict::Down));
        assert_eq!(judge(&flags(false, false), Some(TANTO)), (false, Verdict::Up));
    }

    /// macOS manda piu eventi per la stessa pressione: non devono diventare
    /// pressioni ripetute.
    #[test]
    fn gli_eventi_ripetuti_non_cambiano_niente() {
        assert_eq!(judge(&flags(true, false), Some(POCO)), (true, Verdict::Nothing));
        assert_eq!(judge(&flags(false, false), None), (false, Verdict::Nothing));
    }

    #[test]
    fn fn_sopra_un_modificatore_gia_premuto_non_e_una_dettatura() {
        assert_eq!(judge(&flags(true, true), None), (false, Verdict::Nothing));
    }

    /// I due tasti arrivano insieme: e una combinazione di sistema.
    #[test]
    fn un_modificatore_subito_dopo_fn_annulla() {
        assert_eq!(judge(&flags(true, true), Some(POCO)), (false, Verdict::Cancel));
    }

    /// Il caso che costava la frase: otto secondi di parlato, un dito sfiora
    /// Shift. La dettatura continua.
    #[test]
    fn un_modificatore_a_meta_frase_non_annulla() {
        assert_eq!(judge(&flags(true, true), Some(TANTO)), (true, Verdict::Ignored));

        // Poi il modificatore viene lasciato e fn e ancora giu: niente da dire.
        assert_eq!(judge(&flags(true, false), Some(TANTO)), (true, Verdict::Nothing));
    }

    /// Lasciare fn mentre l'altro modificatore e ancora premuto chiude la
    /// dettatura normalmente: il testo deve arrivare.
    #[test]
    fn rilasciare_fn_con_il_modificatore_ancora_giu_chiude_il_gesto() {
        assert_eq!(judge(&flags(false, true), Some(TANTO)), (false, Verdict::Up));
    }
}
