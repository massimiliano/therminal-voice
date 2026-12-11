//! Il ciclo di vita della dettatura, in un thread solo.
//!
//! Prima questo stato viveva in sei copie: due in Rust, tre in React, una nel
//! payload della pill. Sei copie sono quindici coppie che possono divergere, e
//! ogni guasto visto finora e stato il disallineamento di una di quelle coppie.
//! Correggerne una non riduceva la probabilita della successiva.
//!
//! Qui la fase esiste una volta sola, dentro `Stage`, e la possiede questo
//! thread. Tutto il resto, tasti, annullamenti, fine della pipeline, arriva come
//! comando su un canale e viene servito in ordine. Due cose che prima potevano
//! incrociarsi ora si mettono in fila, e la classe di guasti sparisce invece di
//! essere riparata un caso alla volta.
//!
//! La UI non partecipa: riceve fotogrammi di stato e li disegna.

use std::{
    future::Future,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use crate::{
    config::{self, Engine},
    failure::Failure,
    groq, history,
    logger::log_debug,
    overlay, pending, scribe,
};

/// Due pressioni piu ravvicinate di cosi sono un rimbalzo del contatto, non due
/// gesti. Senza questa soglia un rimbalzo apre e chiude una dettatura a vuoto.
const PRESS_DEBOUNCE: Duration = Duration::from_millis(30);

/// Un rilascio piu breve di cosi, seguito da una nuova pressione, e ancora lo
/// stesso gesto: capita di allentare il dito a meta frase. Il rilascio viene
/// differito e annullato se il tasto torna giu, cosi la dettatura non si spezza.
const RELEASE_GRACE: Duration = Duration::from_millis(50);

/// Mostra un errore nella pill e dice fino a quando deve restare.
///
/// Il tempo lo tiene il coordinatore, non un timer nella webview. Un timer
/// esterno non sa cosa sta succedendo quando scade, ed è esattamente così che
/// l'errore di una dettatura finiva per troncare quella dopo. Quanto dura lo
/// decide la lunghezza del messaggio: vedi `overlay::reading_time`.
fn show_error(app: &AppHandle, message: &str, action: &str) -> Instant {
    overlay::publish_error(app, message, action);
    Instant::now() + overlay::reading_time(message, action)
}

/// Come sopra, per una cosa da dire che non è un errore.
fn show_note(app: &AppHandle, message: &str, action: &str) -> Instant {
    overlay::publish_note(app, message, action);
    Instant::now() + overlay::reading_time(message, action)
}

/// Quanto resta visibile la conferma di riuscita.
const DONE_DISPLAY: Duration = Duration::from_millis(900);

/// Oltre questo tempo la pipeline e considerata persa e si torna a riposo.
///
/// Non dovrebbe mai scattare. Esiste perche un'app che si blocca per sempre e
/// molto peggio di una che perde una frase, e questa app si e gia bloccata.
const PIPELINE_WATCHDOG: Duration = Duration::from_secs(45);

/// Sotto questa durata il gesto e stato un tocco, non una dettatura.
const MIN_RECORDING: Duration = Duration::from_millis(350);

/// Tetto di tutti i tentativi di trascrizione messi insieme. Sta sotto il
/// watchdog di proposito: se il tempo finisce deve accorgersene la pipeline, che
/// sa dire "non e riuscita, l'audio e da parte", e non il watchdog, che sa solo
/// dire "ha impiegato troppo".
const PIPELINE_BUDGET: Duration = Duration::from_secs(42);

/// Dopo un fallimento che puo passare da solo si riprova una volta, senza
/// chiedere niente. Solo se il fallimento e stato rapido: una rete che cade si
/// vede in un attimo, mentre dopo un tempo scaduto l'utente ha gia aspettato
/// abbastanza e deve tornare a decidere lui.
const RETRY_DELAY: Duration = Duration::from_millis(1200);
const RETRY_ONLY_WITHIN: Duration = Duration::from_secs(8);

/// Una dettatura annullata dopo cosi tanto parlato viene tenuta da parte.
///
/// Annullare vuol dire premere un tasto mentre fn e giu. A meta di una frase
/// lunga e quasi sempre un dito finito dove non doveva, e chi ha parlato per
/// venti secondi non deve ripeterli. Sotto questa soglia era una combinazione
/// di tasti o un ripensamento, e non c'e niente da salvare.
const CANCEL_KEEP: Duration = Duration::from_secs(2);

/// Il testo provvisorio della dettatura in corso, per la pill.
///
/// Lo scrive la sessione in tempo reale e lo legge chi pubblica i fotogrammi
/// della registrazione, che resta l'unico a parlare con la pill.
static LIVE_TEXT: Mutex<String> = Mutex::new(String::new());

fn set_live_text(text: &str) {
    if let Ok(mut current) = LIVE_TEXT.lock() {
        current.clear();
        current.push_str(text);
    }
}

fn live_text() -> String {
    LIVE_TEXT.lock().map(|text| text.clone()).unwrap_or_default()
}

static SENDER: OnceLock<Sender<Command>> = OnceLock::new();
static LEVEL_TICKER_RUNNING: AtomicBool = AtomicBool::new(false);

/// Vero quando il coordinatore non ha niente per le mani. Lo scrive solo lui, e
/// serve all'osservatore dello stato per sapere quando puo parlare senza
/// sovrascrivere una dettatura in corso.
static PIPELINE_IDLE: AtomicBool = AtomicBool::new(true);

/// Numero di serie della dettatura corrente.
///
/// La pipeline lavora su un altro thread e puo metterci qualche secondo. Se nel
/// frattempo l'utente **annulla**, il testo vecchio non deve piu apparire:
/// arriverebbe con secondi di ritardo, in un campo che nel frattempo e cambiato.
/// La pipeline si porta dietro il numero con cui e partita e si ferma da sola se
/// non e piu quello corrente.
///
/// Cominciare una dettatura nuova invece **non** cambia il numero. Le due sono
/// indipendenti da quando l'audio e chiuso, e la precedente l'utente l'ha voluta:
/// buttarla via solo perche ha ripreso a parlare sarebbe perdere il suo lavoro.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Cosa puo succedere alla dettatura. Ogni ingresso del sistema diventa uno di
/// questi, e vengono serviti uno alla volta.
pub enum Command {
    /// Il tasto del gesto e stato premuto.
    GestureDown,
    /// Il tasto del gesto e stato rilasciato.
    GestureUp,
    /// Il gesto va abbandonato: l'utente ha premuto un tasto normale, oppure ha
    /// cambiato idea.
    Cancel(&'static str),
    /// La pipeline ha finito, bene o male.
    Finished(Outcome),
    /// Rimetti l'ultima dettatura dove sta il cursore adesso.
    ///
    /// Passa dal canale come tutto il resto: cosi non puo incrociarsi con una
    /// dettatura in corso, che e esattamente il genere di incrocio che questa
    /// architettura esiste per impedire.
    PasteLast,
}

pub enum Outcome {
    Inserted {
        text: String,
        duration_ms: u64,
        /// Quanto ha aspettato l'utente fra il rilascio e il testo.
        transcription_ms: u64,
    },
    Failed {
        message: String,
        /// L'audio è rimasto da parte: ⌃⌘V lo ritrascrive.
        recoverable: bool,
    },
}

/// La fase, in un posto solo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Recording,
    Working,
    /// Mostra l'esito e torna a riposo da solo.
    Showing,
}

/// Vero quando la dettatura funzionerebbe davvero, adesso.
///
/// Non basta che l'app sia aperta: servono i due permessi di sistema, il
/// microfono, una chiave API e un tap che stia ricevendo eventi. Se manca una
/// di queste cose premere fn non produce niente, ed e indistinguibile da un
/// guasto finche qualcuno non lo dice.
pub fn is_ready(app: &AppHandle) -> bool {
    #[cfg(target_os = "macos")]
    {
        use crate::macos::permissions::{self, PermissionState};

        let permessi = permissions::snapshot();
        let concessi = permessi.accessibility == PermissionState::Granted
            && permessi.input_monitoring == PermissionState::Granted
            && permessi.microphone == PermissionState::Granted;

        if !concessi || !crate::macos::gesture::is_running() {
            return false;
        }
    }

    !config::load(app).active_key().is_empty()
}

/// Tiene aggiornato l'indicatore di riposo senza che l'utente debba riavviare.
///
/// Un permesso concesso mentre l'app e in esecuzione deve accendere la pill da
/// solo: chiedere un riavvio per vedere il proprio lavoro riflesso e il genere
/// di attrito che fa credere che l'app sia rotta.
fn start_readiness_watcher(app: AppHandle) {
    thread::Builder::new()
        .name("stato-di-prontezza".into())
        .spawn(move || {
            let mut ultimo: Option<(bool, Option<pending::State>)> = None;

            loop {
                // Solo a riposo: durante una dettatura la fase la comanda il
                // coordinatore, e sovrascriverla da qui sarebbe reintrodurre
                // proprio il secondo scrittore che abbiamo appena tolto. A
                // riposo vuol dire anche che la pill non sta mostrando un
                // messaggio: quello ha il suo tempo, e non va accorciato.
                if !LEVEL_TICKER_RUNNING.load(Ordering::SeqCst)
                    && PIPELINE_IDLE.load(Ordering::SeqCst)
                    && overlay::is_resting()
                {
                    let pronta = is_ready(&app);
                    // Anche una dettatura rimasta in sospeso cambia quello che
                    // la pill dice a riposo, e scade da sola: quando scade la
                    // pill deve smettere di proporla.
                    let adesso = (pronta, pending::waiting());

                    if ultimo != Some(adesso) {
                        if ultimo.map(|(prima, _)| prima) != Some(pronta) {
                            log_debug(format!(
                                "stato: {}",
                                if pronta { "pronta" } else { "non pronta" }
                            ));
                            crate::set_tray_status(pronta);
                        }
                        ultimo = Some(adesso);
                        overlay::publish_idle(&app, pronta);
                    }
                }

                thread::sleep(Duration::from_secs(3));
            }
        })
        .expect("thread dello stato");
}

pub fn send(command: Command) {
    if let Some(sender) = SENDER.get() {
        if sender.send(command).is_err() {
            log_debug("coordinatore: canale chiuso, comando perso");
        }
    }
}


pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<Command>();

    if SENDER.set(tx).is_err() {
        log_debug("coordinatore gia avviato");
        return;
    }

    thread::Builder::new()
        .name("coordinatore-dettatura".into())
        .spawn(move || {
            let mut stage = Stage::Idle;
            let mut last_press: Option<Instant> = None;
            let mut pending_release: Option<Instant> = None;
            let mut stage_deadline: Option<Instant> = None;
            let mut recording_since: Option<Instant> = None;
            // La sessione in tempo reale della dettatura in corso. La possiede
            // questo thread come tutto il resto: nasce alla pressione, e al
            // rilascio passa alla pipeline oppure viene abbandonata qui.
            let mut live: Option<scribe::LiveSession> = None;

            log_debug("coordinatore avviato");
            start_readiness_watcher(app.clone());

            loop {
                // Un punto solo in cui si racconta a chi guarda da fuori se il
                // coordinatore sia libero. Qui `stage` riflette gia l'ultimo
                // comando servito, quindi il valore e sempre coerente, cosa che
                // non sarebbe vera aggiornandolo sparso a ogni assegnazione.
                PIPELINE_IDLE.store(stage == Stage::Idle, Ordering::SeqCst);

                // Il prossimo risveglio e la scadenza piu vicina fra il rilascio
                // differito e la fine della fase corrente. Tenerle qui, invece
                // che in timer sparsi, e cio che impedisce a una scadenza vecchia
                // di intromettersi in un gesto nuovo.
                let deadline = match (pending_release, stage_deadline) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                };

                let command = match deadline {
                    Some(deadline) => {
                        let wait = deadline.saturating_duration_since(Instant::now());
                        match rx.recv_timeout(wait) {
                            Ok(command) => Some(command),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    None => match rx.recv() {
                        Ok(command) => Some(command),
                        Err(_) => break,
                    },
                };

                let Some(command) = command else {
                    // Nessun comando: e scaduto qualcosa.
                    let now = Instant::now();

                    if pending_release.is_some_and(|deadline| now >= deadline) {
                        pending_release = None;
                        if stage == Stage::Recording {
                            finish_recording(
                                &app,
                                &mut stage,
                                &mut stage_deadline,
                                &mut recording_since,
                                &mut live,
                            );
                        }
                        continue;
                    }

                    if stage_deadline.is_some_and(|deadline| now >= deadline) {
                        stage_deadline = None;
                        match stage {
                            Stage::Working => {
                                log_debug("coordinatore: pipeline scaduta, torno a riposo");
                                GENERATION.fetch_add(1, Ordering::SeqCst);
                                stage_deadline = Some(show_error(
                                    &app,
                                    "La dettatura ha impiegato troppo tempo",
                                    "",
                                ));
                                stage = Stage::Showing;
                            }
                            Stage::Showing => {
                                stage = Stage::Idle;
                                overlay::publish_idle(&app, is_ready(&app));
                            }
                            _ => {}
                        }
                    }

                    continue;
                };

                match command {
                    Command::GestureDown => {
                        // Il tasto e tornato giu mentre il rilascio era ancora in
                        // sospeso: era la stessa dettatura, non una nuova.
                        if pending_release.take().is_some() {
                            log_debug("coordinatore: rilascio annullato, il gesto continua");
                            continue;
                        }

                        let now = Instant::now();
                        if last_press.is_some_and(|last| now.duration_since(last) < PRESS_DEBOUNCE) {
                            log_debug("coordinatore: pressione troppo ravvicinata, ignorata");
                            continue;
                        }
                        last_press = Some(now);

                        match stage {
                            // Anche mentre la precedente sta ancora elaborando.
                            // Rifiutare il gesto era una scelta prudente e
                            // sbagliata: la pipeline dura mezzo secondo, ma chi
                            // ricomincia subito a parlare non riceveva niente e
                            // non aveva modo di capire perche. Le due dettature
                            // sono indipendenti da quando l'audio e chiuso, e
                            // possono benissimo correre in parallelo.
                            Stage::Idle | Stage::Showing | Stage::Working => {
                                // Una nuova dettatura chiude il discorso con
                                // l'esito precedente: la scadenza di quello non
                                // deve piu poter toccare niente.
                                stage_deadline = None;

                                match crate::macos::audio::start_capture() {
                                    Ok(()) => {
                                        // Nessun cambio di numero di serie: la
                                        // pipeline in volo appartiene a una
                                        // dettatura che l'utente ha voluto e
                                        // deve arrivare a destinazione. Il
                                        // numero cambia solo quando si annulla,
                                        // che e l'unico caso in cui il testo
                                        // vecchio non va piu consegnato.
                                        stage = Stage::Recording;
                                        recording_since = Some(Instant::now());
                                        set_live_text("");
                                        live = start_live_session(&app, live.take());
                                        start_level_ticker(app.clone());
                                        overlay::publish_recording(&app, 0, "");
                                        log_debug("coordinatore: registrazione avviata");
                                    }
                                    Err(error) => {
                                        log_debug(format!(
                                            "coordinatore: avvio registrazione fallito: {error}"
                                        ));
                                        stage = Stage::Showing;
                                        stage_deadline = Some(show_error(&app, &error, ""));
                                    }
                                }
                            }
                            Stage::Recording => {}
                        }
                    }

                    Command::GestureUp => {
                        if stage != Stage::Recording {
                            continue;
                        }

                        // Non si chiude subito: un rilascio brevissimo seguito da
                        // una nuova pressione e ancora lo stesso gesto.
                        if pending_release.is_none() {
                            pending_release = Some(Instant::now() + RELEASE_GRACE);
                        }
                    }

                    Command::Cancel(reason) => {
                        pending_release = None;

                        match stage {
                            Stage::Recording => {
                                log_debug(format!("coordinatore: dettatura annullata ({reason})"));
                                stop_level_ticker();
                                set_live_text("");
                                let capture = crate::macos::audio::stop_capture();
                                if let Some(session) = live.take() {
                                    session.abort();
                                }
                                let elapsed = recording_since
                                    .take()
                                    .map(|start| start.elapsed())
                                    .unwrap_or_default();
                                GENERATION.fetch_add(1, Ordering::SeqCst);

                                match capture {
                                    // C'era del parlato, e non poco: resta da
                                    // parte per un minuto e mezzo, e la pill dice
                                    // come riprenderlo.
                                    Ok(result) if elapsed >= CANCEL_KEEP => {
                                        log_debug(format!(
                                            "coordinatore: annullata dopo {} ms di parlato, audio tenuto da parte",
                                            result.duration_ms
                                        ));
                                        let held = pending::hold(result.wav, result.duration_ms);
                                        pending::mark(held, pending::State::Cancelled);
                                        stage = Stage::Showing;
                                        stage_deadline =
                                            Some(show_note(&app, "Annullata", "la recupera"));
                                    }
                                    _ => {
                                        stage = Stage::Idle;
                                        stage_deadline = None;
                                        overlay::publish_idle(&app, is_ready(&app));
                                    }
                                }
                            }
                            Stage::Working => {
                                // La pipeline non si puo fermare a meta, ma si puo
                                // impedirle di consegnare: il numero di serie cambia
                                // e il testo verra scartato invece che incollato in
                                // un campo che nel frattempo e cambiato.
                                log_debug(format!(
                                    "coordinatore: annullata durante l'elaborazione ({reason}), il risultato verra scartato"
                                ));
                                GENERATION.fetch_add(1, Ordering::SeqCst);
                                stage = Stage::Idle;
                                stage_deadline = None;
                                overlay::publish_idle(&app, is_ready(&app));
                            }
                            Stage::Showing => {
                                stage = Stage::Idle;
                                stage_deadline = None;
                                overlay::publish_idle(&app, is_ready(&app));
                            }
                            Stage::Idle => {}
                        }
                    }

                    Command::PasteLast => {
                        // Non mentre si registra: l'utente sta gia dettando, e
                        // incollargli sotto il naso il testo di prima sarebbe
                        // un secondo scrittore sullo stesso campo.
                        if stage == Stage::Recording {
                            log_debug("ripescaggio ignorato: dettatura in corso");
                            continue;
                        }

                        // L'ultima dettatura e quella che l'utente ha fatto per
                        // ultima, anche se non e mai diventata testo. Se il suo
                        // audio e ancora da parte, ripescarla vuol dire
                        // trascriverla adesso, non incollare quella di prima.
                        if let Some((held, wav, duration_ms)) = pending::begin_retry() {
                            log_debug(format!(
                                "ripescaggio: riprovo la dettatura rimasta in sospeso, {duration_ms} ms di audio"
                            ));
                            stage = Stage::Working;
                            stage_deadline = Some(Instant::now() + PIPELINE_WATCHDOG);
                            overlay::publish_working(&app);
                            spawn_retry(app.clone(), held, wav, duration_ms);
                            continue;
                        }

                        match history::last_text() {
                            Some(testo) => {
                                let caratteri = testo.chars().count();

                                match crate::macos::paste::paste_at_cursor(&testo) {
                                    Ok(()) => {
                                        log_debug(format!(
                                            "ripescaggio: reinserita l'ultima dettatura, {caratteri} caratteri"
                                        ));
                                        overlay::publish_done(&app);
                                        stage_deadline = Some(Instant::now() + DONE_DISPLAY);
                                    }
                                    Err(errore) => {
                                        stage_deadline = Some(show_error(&app, &errore, ""));
                                    }
                                }
                            }
                            None => {
                                stage_deadline = Some(show_note(
                                    &app,
                                    "Non c'è ancora niente da riprendere",
                                    "",
                                ));
                            }
                        }

                        stage = Stage::Showing;
                    }

                    Command::Finished(outcome) => {
                        // La pill mostra l'esito solo se l'utente sta ancora
                        // aspettando questo. Se ha gia ricominciato a parlare,
                        // interromperlo per dirgli com'e andata la precedente
                        // sarebbe peggio che tacere.
                        let da_mostrare = stage == Stage::Working;

                        match outcome {
                            Outcome::Inserted {
                                text,
                                duration_ms,
                                transcription_ms,
                            } => {
                                log_debug(format!(
                                    "coordinatore: inserito, {} caratteri",
                                    text.chars().count()
                                ));
                                // La cronologia si scrive sempre: la dettatura e
                                // riuscita, e questo non dipende da cosa sta
                                // facendo l'utente adesso.
                                history::record(&app, &text, duration_ms, transcription_ms);

                                if da_mostrare {
                                    overlay::publish_done(&app);
                                    stage_deadline = Some(Instant::now() + DONE_DISPLAY);
                                }
                            }
                            Outcome::Failed {
                                message,
                                recoverable,
                            } => {
                                log_debug(format!(
                                    "coordinatore: fallita: {message}{}",
                                    if recoverable { ", audio da parte" } else { "" }
                                ));

                                if da_mostrare {
                                    let rimedio = if recoverable { "riprova" } else { "" };
                                    stage_deadline = Some(show_error(&app, &message, rimedio));
                                }
                            }
                        }

                        if da_mostrare {
                            stage = Stage::Showing;
                        }
                    }
                }
            }

            log_debug("coordinatore terminato");
        })
        .expect("thread del coordinatore");
}

/// Apre la sessione in tempo reale per la dettatura che comincia adesso.
///
/// Si apre alla pressione e non al rilascio: la connessione costa tre o quattro
/// decimi di secondo, e spesi mentre l'utente sta gia parlando non li paga
/// nessuno. L'audio registrato nel frattempo non si perde, parte tutto insieme
/// appena la connessione e pronta.
///
/// Restituisce `None` quando il motore scelto non e in tempo reale, o manca la
/// chiave: in quel caso la pipeline fara tutto al rilascio, come prima.
fn start_live_session(
    app: &AppHandle,
    previous: Option<scribe::LiveSession>,
) -> Option<scribe::LiveSession> {
    // Non dovrebbe essercene una: quella di prima e passata alla pipeline al
    // rilascio. Se c'e, e rimasta appesa, e lasciarla aperta terrebbe viva una
    // connessione che nessuno ascolta piu.
    if let Some(session) = previous {
        session.abort();
    }

    let config = config::load(app);

    if config.engine != Engine::ElevenLabs || config.elevenlabs_api_key.trim().is_empty() {
        return None;
    }

    let mut cursor = 0usize;

    // Un parziale vuoto arriva a ogni conferma intermedia, quando il segmento
    // ricomincia. Mostrarlo svuoterebbe la pill per un istante a meta discorso:
    // resta quello di prima finche non c'e qualcosa di nuovo da leggere.
    let on_partial: Option<scribe::PartialSink> = config.live_text.then(|| {
        Box::new(|text: &str| {
            if !text.trim().is_empty() {
                set_live_text(text);
            }
        }) as scribe::PartialSink
    });

    Some(scribe::LiveSession::start(
        scribe_options(&config),
        move || crate::macos::audio::drain_pcm16(&mut cursor),
        on_partial,
    ))
}

fn scribe_options(config: &config::Config) -> scribe::Options {
    scribe::Options {
        api_key: config.elevenlabs_api_key.clone(),
        language: config.language.clone(),
        keyterms: config.keyterms.clone(),
        clean_fillers: config.clean_fillers,
    }
}

/// Chiude la registrazione e consegna il resto alla pipeline.
fn finish_recording(
    app: &AppHandle,
    stage: &mut Stage,
    stage_deadline: &mut Option<Instant>,
    recording_since: &mut Option<Instant>,
    live: &mut Option<scribe::LiveSession>,
) {
    stop_level_ticker();
    set_live_text("");

    let elapsed = recording_since
        .take()
        .map(|start| start.elapsed())
        .unwrap_or_default();

    let capture = crate::macos::audio::stop_capture();

    if elapsed < MIN_RECORDING {
        log_debug(format!(
            "coordinatore: gesto troppo breve ({} ms), scartato",
            elapsed.as_millis()
        ));
        if let Some(session) = live.take() {
            session.abort();
        }
        *stage = Stage::Idle;
        *stage_deadline = None;
        overlay::publish_idle(app, is_ready(app));
        return;
    }

    match capture {
        Ok(result) => {
            *stage = Stage::Working;
            *stage_deadline = Some(Instant::now() + PIPELINE_WATCHDOG);
            overlay::publish_working(app);
            spawn_pipeline(app.clone(), result, live.take());
        }
        Err(error) => {
            // Silenzio o microfono muto: quello che la sessione ha sentito non
            // e parlato, e il suo testo non va aspettato.
            if let Some(session) = live.take() {
                session.abort();
            }
            *stage = Stage::Showing;
            *stage_deadline = Some(show_error(app, &user_message(&error), ""));
        }
    }
}

/// Traduce i codici interni in qualcosa che si possa leggere.
///
/// Finivano nella pill cosi com'erano, e l'utente si e trovato davanti la parola
/// "SILENCE" dopo aver parlato per sedici secondi. Un codice mostrato a chi non
/// puo saperne il significato non e un messaggio d'errore, e rumore.
fn user_message(error: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        use crate::macos::audio::{DEAD_INPUT_ERROR, SILENCE_ERROR};

        if error == SILENCE_ERROR {
            return "Non ho sentito niente".to_string();
        }

        if error == DEAD_INPUT_ERROR {
            // Distinto dal precedente di proposito: qui non e l'utente a essere
            // stato zitto, e il microfono a non aver consegnato audio. Mandarlo a
            // parlare piu forte sarebbe mandarlo nel posto sbagliato.
            return "Microfono muto: controlla che non sia in uso altrove".to_string();
        }
    }

    error.to_string()
}

/// Dal parlato al testo, con il motore scelto e le sue riserve.
///
/// Con ElevenLabs le strade sono tre, in ordine. La sessione in tempo reale ha
/// gia quasi tutto l'audio e risponde in un paio di decimi. Se non puo dare un
/// testo intero (non e partita, e caduta, o la dettatura e andata oltre il
/// limite senza una pausa di fine frase) la stessa registrazione viene
/// trascritta tutta insieme. Se anche quella fallisce e c'e una chiave Groq, si
/// usa Groq: un credito esaurito o un servizio giu non devono costare la frase
/// a chi l'ha appena detta.
///
/// Restituisce il testo e il nome della strada che l'ha prodotto, per il log.
async fn transcribe(
    config: &config::Config,
    capture: crate::macos::audio::CaptureResult,
    live: Option<scribe::LiveSession>,
) -> Result<(String, &'static str), Failure> {
    let crate::macos::audio::CaptureResult { wav, pcm, .. } = capture;

    if let Some(session) = live {
        if config.engine != Engine::ElevenLabs {
            session.abort();
        } else {
            match session.finish(pcm).await {
                Ok(result) if !result.text.trim().is_empty() => {
                    log_debug(format!(
                        "pipeline: tempo reale, conferma dopo {} ms, {} segmenti",
                        result.wait_ms, result.segments
                    ));
                    return Ok((result.text, "scribe in tempo reale"));
                }
                // Il controllo sul parlato ha gia detto che una voce c'era: un
                // testo vuoto qui merita una seconda opinione prima di dire
                // all'utente che non ha detto niente.
                Ok(_) => log_debug("pipeline: tempo reale senza testo, passo alla riserva"),
                Err(error) => log_debug(format!(
                    "pipeline: tempo reale non disponibile ({error}), passo alla riserva"
                )),
            }
        }
    }

    transcribe_recorded(config, wav).await
}

/// Trascrive una registrazione gia chiusa, tutta insieme.
///
/// E la parte delle riserve che non ha bisogno di una sessione aperta, quindi
/// serve due volte: subito, quando il tempo reale non ha dato un testo, e piu
/// tardi, quando si riprova una dettatura rimasta in sospeso.
async fn transcribe_recorded(
    config: &config::Config,
    wav: Vec<u8>,
) -> Result<(String, &'static str), Failure> {
    if config.engine == Engine::Groq {
        if config.groq_api_key.trim().is_empty() {
            return Err(Failure::permanent("Manca la chiave API di Groq"));
        }

        return groq::transcribe(wav, &config.groq_api_key, &config.whisper_model, &config.language)
            .await
            .map(|text| (text, "groq"));
    }

    if config.elevenlabs_api_key.trim().is_empty() {
        return Err(Failure::permanent("Manca la chiave API di ElevenLabs"));
    }

    // Una copia della registrazione solo se c'e un'ultima strada che potrebbe
    // servirsene.
    let reserve = (!config.groq_api_key.trim().is_empty()).then(|| wav.clone());

    match scribe::transcribe_batch(wav, &scribe_options(config)).await {
        Ok(text) => Ok((text, "scribe intero")),
        Err(first) => match reserve {
            Some(wav) => {
                log_debug(format!(
                    "pipeline: ElevenLabs non disponibile ({first}), passo a Groq"
                ));
                groq::transcribe(wav, &config.groq_api_key, &config.whisper_model, &config.language)
                    .await
                    .map(|text| (text, "groq di riserva"))
                    // Il primo errore e quello che spiega il guasto: Groq era
                    // solo il tentativo di salvare la frase. Ma se uno dei due
                    // puo passare da solo, vale la pena riprovare.
                    .map_err(|second| Failure {
                        message: first.message,
                        transient: first.transient || second.transient,
                    })
            }
            None => Err(first),
        },
    }
}

/// Tiene un tentativo dentro il tempo che resta alla pipeline.
async fn bounded<F>(started: Instant, attempt: F) -> Result<(String, &'static str), Failure>
where
    F: Future<Output = Result<(String, &'static str), Failure>>,
{
    let left = PIPELINE_BUDGET.saturating_sub(started.elapsed());

    tokio::time::timeout(left, attempt)
        .await
        .unwrap_or_else(|_| Err(Failure::transient("Il servizio non ha risposto in tempo")))
}

/// Trascrive e inserisce. Gira fuori dal coordinatore, che deve restare libero
/// di ricevere comandi mentre questo lavora.
fn spawn_pipeline(
    app: AppHandle,
    capture: crate::macos::audio::CaptureResult,
    live: Option<scribe::LiveSession>,
) {
    let generation = GENERATION.load(Ordering::SeqCst);

    tauri::async_runtime::spawn(async move {
        let config = config::load(&app);
        let duration_ms = capture.duration_ms;
        let started = Instant::now();

        // Prima di tentare qualunque cosa l'audio va da parte. Da qui in poi
        // puo cadere la rete, scadere il tempo o arrivare un annullamento: la
        // registrazione resta, e si butta solo quando il testo e stato inserito.
        let held = pending::hold(capture.wav.clone(), duration_ms);

        let mut result = bounded(started, transcribe(&config, capture, live)).await;

        if let Err(failure) = &result {
            if failure.transient && started.elapsed() < RETRY_ONLY_WITHIN {
                log_debug(format!(
                    "pipeline: nessuna strada ha risposto ({failure}), riprovo fra poco"
                ));
                tokio::time::sleep(RETRY_DELAY).await;

                if let Some(wav) = pending::copy(held) {
                    result = bounded(started, transcribe_recorded(&config, wav)).await;
                }
            }
        }

        deliver(generation, held, result, duration_ms, started);
    });
}

/// Ritrascrive una dettatura rimasta in sospeso, su richiesta dell'utente.
fn spawn_retry(app: AppHandle, held: u64, wav: Vec<u8>, duration_ms: u64) {
    let generation = GENERATION.load(Ordering::SeqCst);

    tauri::async_runtime::spawn(async move {
        let config = config::load(&app);
        let started = Instant::now();
        let result = bounded(started, transcribe_recorded(&config, wav)).await;

        deliver(generation, held, result, duration_ms, started);
    });
}

/// Porta l'esito a destinazione: il testo nel campo, oppure il motivo nella
/// pill e l'audio che resta da parte.
fn deliver(
    generation: u64,
    held: u64,
    result: Result<(String, &'static str), Failure>,
    duration_ms: u64,
    started: Instant,
) {
    // Vero finche questa dettatura e ancora quella che l'utente sta aspettando.
    let still_wanted = || GENERATION.load(Ordering::SeqCst) == generation;

    let (transcript, route) = match result {
        Ok(result) => result,
        Err(failure) => {
            pending::mark(held, pending::State::Failed);
            log_debug(format!(
                "pipeline: nessun testo ({failure}), audio tenuto da parte"
            ));
            send(Command::Finished(Outcome::Failed {
                message: failure.message,
                recoverable: true,
            }));
            return;
        }
    };

    if transcript.trim().is_empty() {
        // Il servizio ha ascoltato e non ha trovato parole: riprovare darebbe
        // la stessa risposta, quindi non c'e niente da tenere.
        pending::clear(held);
        send(Command::Finished(Outcome::Failed {
            message: "Non ho sentito niente da trascrivere".to_string(),
            recoverable: false,
        }));
        return;
    }

    let transcription_ms = started.elapsed().as_millis() as u64;

    log_debug(format!(
        "pipeline: trascritto in {transcription_ms} ms con {route}, {} caratteri",
        transcript.chars().count()
    ));

    // Quello che ha detto l'utente arriva come lo ha detto.
    //
    // Qui passava una seconda chiamata a un modello che "sistemava" il testo.
    // Un passaggio del genere puo solo allontanarsi da quello che e stato
    // pronunciato: aggiungeva latenza sul percorso critico e ogni tanto
    // riscriveva frasi che andavano gia bene. Per una dettatura la fedelta
    // vale piu della forma, e la forma la puo sistemare chi legge.
    let final_text = transcript;

    // Ultimo controllo prima di toccare gli appunti e la tastiera dell'utente.
    // Da qui in poi l'effetto e visibile e non si torna indietro.
    if !still_wanted() {
        // Annullata mentre si elaborava. Il testo non va incollato in un campo
        // che nel frattempo e cambiato, ma l'audio resta ancora un po': se
        // l'annullamento era un tasto premuto per sbaglio, si riprende.
        pending::mark(held, pending::State::Cancelled);
        log_debug("pipeline: dettatura superata, risultato scartato senza incollare");
        return;
    }

    match crate::macos::paste::paste_at_cursor(&final_text) {
        Ok(()) => {
            pending::clear(held);
            send(Command::Finished(Outcome::Inserted {
                text: final_text,
                duration_ms,
                transcription_ms,
            }))
        }
        // L'unico modo in cui l'incolla fallisce è non riuscire a scrivere
        // negli appunti: il testo quindi non sta da nessuna parte. Prima qui
        // l'audio veniva buttato lo stesso e il messaggio diceva che il testo
        // era rimasto negli appunti, che era falso. Ora l'audio resta, e ⌃⌘V
        // riprova tutto.
        Err(error) => {
            pending::mark(held, pending::State::Failed);
            send(Command::Finished(Outcome::Failed {
                message: error,
                recoverable: true,
            }))
        }
    }
}

/// Manda il livello del microfono alla pill mentre si parla.
///
/// Trenta fotogrammi al secondo bastano perche l'animazione sia fluida, e sono
/// molti meno di quanti ne chiedeva il polling dal lato JavaScript.
fn start_level_ticker(app: AppHandle) {
    if LEVEL_TICKER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::Builder::new()
        .name("livello-microfono".into())
        .spawn(move || {
            let started = Instant::now();

            while LEVEL_TICKER_RUNNING.load(Ordering::SeqCst) {
                crate::macos::audio::keep_up();
                overlay::publish_recording(
                    &app,
                    started.elapsed().as_millis() as u64,
                    &live_text(),
                );
                thread::sleep(Duration::from_millis(33));
            }
        })
        .expect("thread del livello");
}

fn stop_level_ticker() {
    LEVEL_TICKER_RUNNING.store(false, Ordering::SeqCst);
}


