//! L'audio dell'ultima dettatura, finche il suo testo non e arrivato.
//!
//! Prima la registrazione veniva consumata dalla richiesta di trascrizione: se
//! la richiesta falliva, l'audio non esisteva piu. Dal log di quattro mesi: 28
//! dettature perse cosi, 525 secondi di parlato, la piu lunga da 52 secondi, e
//! meno di meta ridettate entro un minuto. A queste si aggiungono quelle
//! annullate per un tasto sfiorato mentre si stava parlando.
//!
//! Qui l'audio viene messo da parte prima di tentare qualunque cosa, e buttato
//! solo quando il testo e stato inserito. Finche resta, la scorciatoia che
//! "ripesca l'ultima dettatura" lo ritrascrive invece di incollare la
//! precedente: l'ultima dettatura e questa, anche se non e ancora testo.
//!
//! Sta in memoria e non su disco. Chiudere l'app lo perde, ed e voluto: una
//! registrazione della voce lasciata su disco senza scadenza e un costo che una
//! comodita rara non ripaga.

use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

/// Una dettatura fallita si puo riprovare a lungo: la rete puo metterci un po'
/// a tornare.
const FAILED_TTL: Duration = Duration::from_secs(30 * 60);

/// Una annullata resta poco. Annullare puo essere stato voluto, e dopo un
/// minuto e mezzo la scorciatoia deve tornare a fare quello che ha sempre
/// fatto, incollare l'ultimo testo riuscito.
const CANCELLED_TTL: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Una trascrizione e in corso: non c'e niente da riprovare.
    InFlight,
    Failed,
    Cancelled,
}

struct Held {
    id: u64,
    wav: Vec<u8>,
    duration_ms: u64,
    state: State,
    since: Instant,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SLOT: Mutex<Option<Held>> = Mutex::new(None);

/// Mette da parte una registrazione, al posto di quella che c'era.
///
/// Un posto solo, non una coda. Chi resta senza rete di solito riprova due o
/// tre volte a dire la stessa cosa: ritrascriverle tutte incollerebbe la frase
/// tre volte.
///
/// Restituisce il numero con cui poi se ne aggiorna lo stato. Due dettature
/// possono correre in parallelo, e l'esito della prima non deve toccare l'audio
/// della seconda.
pub fn hold(wav: Vec<u8>, duration_ms: u64) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);

    if let Ok(mut slot) = SLOT.lock() {
        *slot = Some(Held {
            id,
            wav,
            duration_ms,
            state: State::InFlight,
            since: Instant::now(),
        });
    }

    id
}

/// Cambia lo stato della registrazione, se e ancora quella.
pub fn mark(id: u64, state: State) {
    if let Ok(mut slot) = SLOT.lock() {
        if let Some(held) = slot.as_mut().filter(|held| held.id == id) {
            held.state = state;
            held.since = Instant::now();
        }
    }
}

/// Il testo e arrivato: l'audio non serve piu.
pub fn clear(id: u64) {
    if let Ok(mut slot) = SLOT.lock() {
        if slot.as_ref().is_some_and(|held| held.id == id) {
            *slot = None;
        }
    }
}

/// Una copia dell'audio, per un secondo tentativo dentro la stessa pipeline.
pub fn copy(id: u64) -> Option<Vec<u8>> {
    let slot = SLOT.lock().ok()?;
    slot.as_ref()
        .filter(|held| held.id == id)
        .map(|held| held.wav.clone())
}

fn expired(state: State, age: Duration) -> bool {
    match state {
        State::InFlight => false,
        State::Failed => age > FAILED_TTL,
        State::Cancelled => age > CANCELLED_TTL,
    }
}

/// Dice se c'è una registrazione che si può ancora recuperare, e perché è
/// rimasta lì. Non tocca niente: serve alla pill, che a riposo lo fa vedere.
pub fn waiting() -> Option<State> {
    let slot = SLOT.lock().ok()?;
    let held = slot.as_ref()?;

    if held.state == State::InFlight || expired(held.state, held.since.elapsed()) {
        return None;
    }

    Some(held.state)
}

/// Prende la registrazione rimasta in sospeso per ritrascriverla.
///
/// Restituisce qualcosa solo se c'e una dettatura fallita o annullata non
/// ancora scaduta. La registrazione resta al suo posto, segnata come in corso:
/// se anche questo tentativo fallisce, si puo riprovare ancora.
pub fn begin_retry() -> Option<(u64, Vec<u8>, u64)> {
    let mut slot = SLOT.lock().ok()?;

    if slot
        .as_ref()
        .is_some_and(|held| expired(held.state, held.since.elapsed()))
    {
        *slot = None;
    }

    let held = slot.as_mut()?;

    if held.state == State::InFlight {
        return None;
    }

    held.state = State::InFlight;
    held.since = Instant::now();

    Some((held.id, held.wav.clone(), held.duration_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo stato e uno solo per tutto il processo, e i test girano in parallelo:
    /// questi lo toccano uno alla volta.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn reset() {
        *SLOT.lock().unwrap() = None;
    }

    #[test]
    fn una_dettatura_in_corso_non_si_riprova() {
        let _guard = SERIAL.lock().unwrap();
        reset();

        hold(vec![1, 2, 3], 1000);

        assert!(begin_retry().is_none());
    }

    #[test]
    fn una_dettatura_fallita_si_riprova_e_resta_finche_non_riesce() {
        let _guard = SERIAL.lock().unwrap();
        reset();

        let id = hold(vec![1, 2, 3], 1000);
        mark(id, State::Failed);

        let (again, wav, duration_ms) = begin_retry().expect("da riprovare");
        assert_eq!((again, wav, duration_ms), (id, vec![1, 2, 3], 1000));

        // Mentre il nuovo tentativo e in corso non se ne lancia un secondo.
        assert!(begin_retry().is_none());

        // Fallisce di nuovo: l'audio e ancora li.
        mark(id, State::Failed);
        assert!(begin_retry().is_some());

        // Riesce: non resta niente.
        clear(id);
        assert!(begin_retry().is_none());
    }

    /// Quello che la pill mostra a riposo: c'è qualcosa da recuperare solo se
    /// una dettatura è fallita o è stata annullata, non mentre è in corso, e
    /// chiederlo non la consuma.
    #[test]
    fn si_sa_se_c_e_qualcosa_da_recuperare_senza_toccarlo() {
        let _guard = SERIAL.lock().unwrap();
        reset();

        assert_eq!(waiting(), None);

        let id = hold(vec![1, 2, 3], 1000);
        assert_eq!(waiting(), None, "in corso: niente da proporre");

        mark(id, State::Failed);
        assert_eq!(waiting(), Some(State::Failed));
        assert_eq!(waiting(), Some(State::Failed), "chiedere non consuma");

        mark(id, State::Cancelled);
        assert_eq!(waiting(), Some(State::Cancelled));

        clear(id);
        assert_eq!(waiting(), None);
    }

    /// Due dettature in parallelo: la prima fallisce dopo che la seconda e
    /// partita. Il suo esito non deve segnare come fallito l'audio dell'altra.
    #[test]
    fn l_esito_di_una_dettatura_non_tocca_l_audio_di_un_altra() {
        let _guard = SERIAL.lock().unwrap();
        reset();

        let prima = hold(vec![1], 1000);
        let seconda = hold(vec![2], 2000);

        mark(prima, State::Failed);
        assert!(begin_retry().is_none(), "la seconda e ancora in corso");

        clear(prima);
        mark(seconda, State::Failed);
        let (_, wav, _) = begin_retry().expect("la seconda si puo riprovare");
        assert_eq!(wav, vec![2]);
    }

    #[test]
    fn le_scadenze_dipendono_da_come_e_finita() {
        let poco = Duration::from_secs(60);
        let un_po = Duration::from_secs(5 * 60);
        let troppo = Duration::from_secs(40 * 60);

        assert!(!expired(State::Cancelled, poco));
        assert!(expired(State::Cancelled, un_po));
        assert!(!expired(State::Failed, un_po));
        assert!(expired(State::Failed, troppo));
        assert!(!expired(State::InFlight, troppo));
    }
}
