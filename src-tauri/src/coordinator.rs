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
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use crate::{config, groq, history, logger::log_debug, overlay};

/// Due pressioni piu ravvicinate di cosi sono un rimbalzo del contatto, non due
/// gesti. Senza questa soglia un rimbalzo apre e chiude una dettatura a vuoto.
const PRESS_DEBOUNCE: Duration = Duration::from_millis(30);

/// Un rilascio piu breve di cosi, seguito da una nuova pressione, e ancora lo
/// stesso gesto: capita di allentare il dito a meta frase. Il rilascio viene
/// differito e annullato se il tasto torna giu, cosi la dettatura non si spezza.
const RELEASE_GRACE: Duration = Duration::from_millis(50);

/// Quanto resta visibile un errore prima di tornare a riposo.
///
/// Il tempo lo tiene il coordinatore, non un timer nella webview. Un timer
/// esterno non sa cosa sta succedendo quando scade, ed e esattamente cosi che
/// l'errore di una dettatura finiva per troncare quella dopo.
const ERROR_DISPLAY: Duration = Duration::from_millis(2600);

/// Quanto resta visibile la conferma di riuscita.
const DONE_DISPLAY: Duration = Duration::from_millis(900);

/// Oltre questo tempo la pipeline e considerata persa e si torna a riposo.
///
/// Non dovrebbe mai scattare. Esiste perche un'app che si blocca per sempre e
/// molto peggio di una che perde una frase, e questa app si e gia bloccata.
const PIPELINE_WATCHDOG: Duration = Duration::from_secs(45);

/// Sotto questa durata il gesto e stato un tocco, non una dettatura.
const MIN_RECORDING: Duration = Duration::from_millis(350);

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
    Inserted { text: String, duration_ms: u64 },
    Failed(String),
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

    !config::load(app).api_key.trim().is_empty()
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
            let mut ultimo: Option<bool> = None;

            loop {
                // Solo a riposo: durante una dettatura la fase la comanda il
                // coordinatore, e sovrascriverla da qui sarebbe reintrodurre
                // proprio il secondo scrittore che abbiamo appena tolto.
                if !LEVEL_TICKER_RUNNING.load(Ordering::SeqCst) && PIPELINE_IDLE.load(Ordering::SeqCst)
                {
                    let pronta = is_ready(&app);

                    if ultimo != Some(pronta) {
                        ultimo = Some(pronta);
                        log_debug(format!(
                            "stato: {}",
                            if pronta { "pronta" } else { "non pronta" }
                        ));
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
                                overlay::publish_error(
                                    &app,
                                    "La dettatura ha impiegato troppo tempo.",
                                );
                                stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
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
                                        start_level_ticker(app.clone());
                                        overlay::publish_recording(&app, 0);
                                        log_debug("coordinatore: registrazione avviata");
                                    }
                                    Err(error) => {
                                        log_debug(format!(
                                            "coordinatore: avvio registrazione fallito: {error}"
                                        ));
                                        stage = Stage::Showing;
                                        overlay::publish_error(&app, &error);
                                        stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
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
                                let _ = crate::macos::audio::stop_capture();
                                recording_since = None;
                                GENERATION.fetch_add(1, Ordering::SeqCst);
                                stage = Stage::Idle;
                                stage_deadline = None;
                                overlay::publish_idle(&app, is_ready(&app));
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
                                        overlay::publish_error(&app, &errore);
                                        stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
                                    }
                                }
                            }
                            None => {
                                overlay::publish_error(&app, "Non c'e ancora niente da riprendere.");
                                stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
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
                            Outcome::Inserted { text, duration_ms } => {
                                log_debug(format!(
                                    "coordinatore: inserito, {} caratteri",
                                    text.chars().count()
                                ));
                                // La cronologia si scrive sempre: la dettatura e
                                // riuscita, e questo non dipende da cosa sta
                                // facendo l'utente adesso.
                                history::record(&app, &text, duration_ms);

                                if da_mostrare {
                                    overlay::publish_done(&app);
                                    stage_deadline = Some(Instant::now() + DONE_DISPLAY);
                                }
                            }
                            Outcome::Failed(message) => {
                                log_debug(format!("coordinatore: fallita: {message}"));

                                if da_mostrare {
                                    overlay::publish_error(&app, &message);
                                    stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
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

/// Chiude la registrazione e consegna il resto alla pipeline.
fn finish_recording(
    app: &AppHandle,
    stage: &mut Stage,
    stage_deadline: &mut Option<Instant>,
    recording_since: &mut Option<Instant>,
) {
    stop_level_ticker();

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
            spawn_pipeline(app.clone(), result.wav, result.duration_ms);
        }
        Err(error) => {
            *stage = Stage::Showing;
            *stage_deadline = Some(Instant::now() + ERROR_DISPLAY);
            overlay::publish_error(app, &user_message(&error));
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

/// Trascrive, riscrive, inserisce. Gira fuori dal coordinatore, che deve restare
/// libero di ricevere comandi mentre questo lavora.
fn spawn_pipeline(app: AppHandle, wav: Vec<u8>, duration_ms: u64) {
    let generation = GENERATION.load(Ordering::SeqCst);

    tauri::async_runtime::spawn(async move {
        // Vero finche questa dettatura e ancora quella che l'utente sta aspettando.
        let still_wanted = || GENERATION.load(Ordering::SeqCst) == generation;

        let config = config::load(&app);

        if config.api_key.trim().is_empty() {
            send(Command::Finished(Outcome::Failed(
                "Manca la chiave API di Groq.".to_string(),
            )));
            return;
        }

        let started = Instant::now();

        let transcript = match groq::transcribe(
            wav,
            &config.api_key,
            &config.whisper_model,
            &config.language,
        )
        .await
        {
            Ok(text) => text,
            Err(error) => {
                send(Command::Finished(Outcome::Failed(error)));
                return;
            }
        };

        if transcript.trim().is_empty() {
            send(Command::Finished(Outcome::Failed(
                "Non ho sentito niente da trascrivere.".to_string(),
            )));
            return;
        }

        log_debug(format!(
            "pipeline: trascritto in {} ms, {} caratteri",
            started.elapsed().as_millis(),
            transcript.chars().count()
        ));

        let final_text = if config.rewrite_enabled {
            match groq::rewrite(
                &transcript,
                &config.api_key,
                &config.rewrite_model,
                &config.rewrite_prompt,
            )
            .await
            {
                Ok(text) => text,
                Err(error) => {
                    // Una riscrittura fallita non deve costare la dettatura:
                    // meglio il testo grezzo che niente.
                    log_debug(format!("pipeline: riscrittura fallita, uso il grezzo: {error}"));
                    transcript.clone()
                }
            }
        } else {
            transcript.clone()
        };

        // Ultimo controllo prima di toccare gli appunti e la tastiera dell'utente.
        // Da qui in poi l'effetto e visibile e non si torna indietro.
        if !still_wanted() {
            log_debug("pipeline: dettatura superata, risultato scartato senza incollare");
            return;
        }

        match crate::macos::paste::paste_at_cursor(&final_text) {
            Ok(()) => send(Command::Finished(Outcome::Inserted {
                text: final_text,
                duration_ms,
            })),
            Err(error) => send(Command::Finished(Outcome::Failed(format!(
                "{error} Il testo e rimasto negli appunti."
            )))),
        }
    });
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
                overlay::publish_recording(&app, started.elapsed().as_millis() as u64);
                thread::sleep(Duration::from_millis(33));
            }
        })
        .expect("thread del livello");
}

fn stop_level_ticker() {
    LEVEL_TICKER_RUNNING.store(false, Ordering::SeqCst);
}


