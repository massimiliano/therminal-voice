//! Client ElevenLabs Scribe: dettatura in tempo reale e trascrizione di riserva.
//!
//! Prima l'audio partiva tutto insieme al rilascio del tasto, e l'attesa cresceva
//! con la lunghezza della frase: mezzo secondo per sei secondi di parlato, piu di
//! uno per trenta. Qui l'audio viaggia su un WebSocket mentre si parla, quindi al
//! rilascio resta da aspettare solo l'ultima conferma, circa due decimi di secondo
//! qualunque sia la durata.
//!
//! Tre cose misurate sul servizio vero decidono la forma di questo file, e
//! nessuna delle tre sta scritta in modo evidente nella documentazione:
//!
//! 1. Un segmento lasciato crescere oltre i trenta secondi senza conferma fa
//!    ripartire il modello da capo: la conferma finale restituisce solo l'inizio
//!    del discorso. A 25 e 30 secondi il testo torna intero, a 35 ne tornano
//!    cinque secondi.
//! 2. Confermare a meta frase costa qualita: ogni segmento viene chiuso come una
//!    frase, con punto e maiuscola ("che il deploy. Su Vercel"), e l'inizio del
//!    segmento dopo perde contesto ("Vercelli").
//! 3. Una conferma con meno di 0,3 secondi di audio nuovo non viene solo
//!    rifiutata: chiude la sessione.
//!
//! Da qui la regola: un segmento solo finche si puo, una conferma intermedia solo
//! dove il modello stesso ha appena chiuso una frase e chi parla sta tacendo, e
//! se entro il limite un punto cosi non arriva si rinuncia allo streaming e si
//! trascrive tutto insieme al rilascio. Lenta ma intera batte veloce ma monca.

use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::{
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    Connector,
};

use crate::{failure::Failure, logger::log_debug};

const BATCH_URL: &str = "https://api.elevenlabs.io/v1/speech-to-text";
const LIVE_URL: &str = "wss://api.elevenlabs.io/v1/speech-to-text/realtime";

/// Il modello in tempo reale. Successore di `scribe_v2_realtime`, stesso
/// protocollo.
pub const LIVE_MODEL: &str = "scribe_v3_live";
/// Il modello per l'audio gia registrato, usato quando lo streaming non puo
/// dare un testo intero.
pub const BATCH_MODEL: &str = "scribe_v3";

const SAMPLE_RATE: usize = 16_000;
const FRAME: usize = SAMPLE_RATE / 50; // 20 ms

/// Ogni quanto si legge il microfono per spedire l'audio nuovo.
const SEND_INTERVAL: Duration = Duration::from_millis(80);
/// La documentazione chiede pezzi fra un decimo di secondo e un secondo.
const MAX_CHUNK: usize = SAMPLE_RATE;

/// Oltre questo tempo senza risposta la connessione e data per persa.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// Quanto si aspetta l'ultima conferma dopo il rilascio. In condizioni normali
/// ne bastano due decimi: se non arriva entro questo tempo, la trascrizione di
/// riserva fa prima.
const FINAL_TIMEOUT: Duration = Duration::from_millis(2500);
/// Il tetto visto da chi chiama, che comprende anche una connessione ancora in
/// corso al momento del rilascio.
pub const FINISH_TIMEOUT: Duration = Duration::from_secs(3);
/// Tetto della trascrizione intera. Quaranta secondi di audio ne chiedono due e
/// mezzo, cinque minuti una decina: oltre questo c'e una rete troppo lenta per
/// caricare il file, e conviene dirlo che lasciare la pill a girare.
const BATCH_TIMEOUT: Duration = Duration::from_secs(30);
/// Senza rete la connessione non parte: lo si scopre subito, non allo scadere
/// del tetto.
const BATCH_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Sotto questa durata un segmento resta intero: piu di meta delle dettature
/// finisce prima, e non deve pagare il rischio di una conferma intermedia che
/// non le serve.
///
/// Era sedici secondi. Su cinque spezzoni di parlato vero da 45 secondi, due non
/// trovavano una pausa buona fra i sedici e i ventisei e finivano sulla strada
/// lenta, quasi tre secondi di attesa. Partendo da dodici, e accettando pause
/// da tre decimi, li trovano tutti e cinque.
const SEGMENT_SOFT: usize = 12 * SAMPLE_RATE;
/// Il limite oltre il quale non si lascia crescere un segmento. Sta sotto i
/// trenta secondi a cui il modello riparte da capo, con margine.
const SEGMENT_HARD: usize = 26 * SAMPLE_RATE;
/// Silenzio minimo perche una pausa valga come confine.
const PAUSE_MS: u64 = 300;
/// La frase chiusa deve essere arrivata quando il silenzio era gia cominciato:
/// un parziale piu vecchio parla di un momento in cui la voce c'era ancora.
const PARTIAL_IN_PAUSE_MS: u64 = 150;
/// Il servizio chiude la sessione se si conferma con meno di 0,3 secondi di
/// audio nuovo. Si riempie con silenzio fino a qui, che non cambia il testo.
const MIN_COMMIT: usize = SAMPLE_RATE * 2 / 5;

#[derive(Clone, Debug)]
pub struct Options {
    pub api_key: String,
    pub language: String,
    pub keyterms: Vec<String>,
    /// Toglie "ehm" e simili. E una modalita del modello, non una riscrittura:
    /// le parole dette restano quelle dette.
    pub clean_fillers: bool,
}

#[derive(Debug)]
pub struct LiveText {
    pub text: String,
    /// Dal rilascio del tasto all'ultima conferma.
    pub wait_ms: u64,
    pub segments: usize,
}

/// Dove mandare il testo provvisorio mentre si parla.
pub type PartialSink = Box<dyn Fn(&str) + Send + 'static>;

enum Control {
    /// Il tasto e stato rilasciato. Porta tutta la registrazione a 16 kHz: la
    /// sessione ne spedisce la coda che non ha ancora mandato.
    Finish(Vec<i16>),
    Abort,
}

/// Una dettatura in corso verso il servizio.
pub struct LiveSession {
    control: mpsc::UnboundedSender<Control>,
    result: oneshot::Receiver<Result<LiveText, String>>,
}

impl LiveSession {
    /// Apre la sessione e comincia a spedire quello che `source` consegna.
    ///
    /// `source` viene chiamata a intervalli regolari e restituisce i campioni
    /// nuovi dall'ultima chiamata. Non conosce il microfono: cosi lo stesso
    /// codice si prova con un file, senza altoparlanti e senza permessi.
    ///
    /// `on_partial` riceve il testo provvisorio del segmento in corso ogni volta
    /// che il servizio lo aggiorna. Serve solo a farlo vedere: il testo che
    /// conta e quello confermato, che arriva da `finish`.
    pub fn start<F>(options: Options, source: F, on_partial: Option<PartialSink>) -> Self
    where
        F: FnMut() -> Vec<i16> + Send + 'static,
    {
        let (control_tx, control_rx) = mpsc::unbounded_channel();
        let (result_tx, result_rx) = oneshot::channel();

        tauri::async_runtime::spawn(async move {
            let outcome = run(options, source, on_partial, control_rx).await;
            let _ = result_tx.send(outcome);
        });

        Self {
            control: control_tx,
            result: result_rx,
        }
    }

    /// Chiude la dettatura e restituisce il testo.
    pub async fn finish(self, recording: Vec<i16>) -> Result<LiveText, String> {
        // Se la sessione e gia finita male l'invio fallisce, ed e giusto cosi:
        // l'errore vero sta nel risultato, che si legge subito sotto.
        let _ = self.control.send(Control::Finish(recording));

        match tokio::time::timeout(FINISH_TIMEOUT, self.result).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Err("la sessione in tempo reale si è chiusa senza risultato".into()),
            Err(_) => Err("nessuna conferma dal servizio entro il tempo previsto".into()),
        }
    }

    /// Abbandona la dettatura senza aspettare niente.
    pub fn abort(self) {
        let _ = self.control.send(Control::Abort);
    }
}

#[derive(Deserialize)]
struct ServerMessage {
    message_type: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    error: Option<String>,
}

type Socket = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

fn tls_connector() -> Result<Connector, String> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();

    CONFIG
        .get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

            let config = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .map_err(|error| format!("TLS non configurabile: {error}"))?
            .with_root_certificates(roots)
            .with_no_client_auth();

            Ok(Arc::new(config))
        })
        .clone()
        .map(Connector::Rustls)
}

fn live_url(options: &Options) -> Result<String, String> {
    let mut params: Vec<(&str, String)> = vec![
        ("model_id", LIVE_MODEL.to_string()),
        ("audio_format", format!("pcm_{SAMPLE_RATE}")),
        ("commit_strategy", "manual".to_string()),
    ];

    let language = options.language.trim();
    if !language.is_empty() && language != "auto" {
        params.push(("language_code", language.to_string()));
    }

    if options.clean_fillers {
        params.push(("no_verbatim", "true".to_string()));
    }

    for term in &options.keyterms {
        params.push(("keyterms", term.clone()));
    }

    reqwest::Url::parse_with_params(LIVE_URL, &params)
        .map(|url| url.to_string())
        .map_err(|error| format!("indirizzo del servizio non valido: {error}"))
}

/// Dice cosa e andato storto in parole che l'utente possa usare.
fn describe_handshake_error(error: tokio_tungstenite::tungstenite::Error) -> String {
    use tokio_tungstenite::tungstenite::Error;

    match error {
        Error::Http(response) => match response.status().as_u16() {
            401 | 403 => "ElevenLabs ha rifiutato la chiave API.".to_string(),
            429 => "ElevenLabs sta limitando le richieste, riprova fra poco.".to_string(),
            status => format!("ElevenLabs ha risposto {status} alla connessione."),
        },
        other => format!("connessione a ElevenLabs non riuscita: {other}"),
    }
}

fn parse(text: &str) -> Option<ServerMessage> {
    serde_json::from_str::<ServerMessage>(text).ok()
}

/// Vero per tutto cio che non e uno dei tre messaggi attesi. Il servizio ha una
/// dozzina di tipi di errore, e ne aggiunge: elencarli significherebbe trattare
/// da buono il primo che non conosciamo.
fn is_failure(message: &ServerMessage) -> bool {
    !matches!(
        message.message_type.as_str(),
        "session_started"
            | "partial_transcript"
            | "committed_transcript"
            | "committed_transcript_with_timestamps"
    )
}

fn failure_text(message: ServerMessage) -> String {
    match message.error {
        Some(detail) if !detail.trim().is_empty() => {
            format!("{}: {}", message.message_type, detail.trim())
        }
        _ => message.message_type,
    }
}

async fn connect(options: &Options) -> Result<Socket, String> {
    let key = options.api_key.trim();
    if key.is_empty() {
        return Err("Manca la chiave API di ElevenLabs.".into());
    }

    let mut request = live_url(options)?
        .into_client_request()
        .map_err(|error| format!("richiesta non costruibile: {error}"))?;
    request.headers_mut().insert(
        "xi-api-key",
        HeaderValue::from_str(key).map_err(|_| "La chiave API di ElevenLabs contiene caratteri non validi.".to_string())?,
    );

    let (mut socket, _) =
        tokio_tungstenite::connect_async_tls_with_config(request, None, true, Some(tls_connector()?))
            .await
            .map_err(describe_handshake_error)?;

    // Il servizio apre con `session_started`. Una chiave senza permessi o un
    // parametro sbagliato arrivano qui come messaggio d'errore, non come
    // rifiuto della connessione.
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                let Some(message) = parse(text.as_str()) else {
                    continue;
                };

                if message.message_type == "session_started" {
                    return Ok(socket);
                }

                if is_failure(&message) {
                    return Err(failure_text(message));
                }
            }
            Some(Ok(Message::Close(_))) | None => {
                return Err("ElevenLabs ha chiuso la connessione prima di cominciare.".into())
            }
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(format!("connessione interrotta: {error}")),
        }
    }
}

/// Prova che la chiave apra davvero una sessione di dettatura.
///
/// Interrogare l'account sarebbe piu semplice, ma una chiave con permessi
/// limitati puo trascrivere senza poter leggere l'account: la prova giusta e
/// fare la cosa che poi servira.
pub async fn test_connection(api_key: &str) -> Result<(), String> {
    let options = Options {
        api_key: api_key.to_string(),
        language: "auto".to_string(),
        keyterms: Vec::new(),
        clean_fillers: false,
    };

    let mut socket = tokio::time::timeout(CONNECT_TIMEOUT, connect(&options))
        .await
        .map_err(|_| "ElevenLabs non ha risposto entro il tempo previsto.".to_string())??;

    let _ = socket.close(None).await;
    Ok(())
}

/// Riconosce le pause mentre l'audio passa.
///
/// Stesso criterio del controllo sul parlato in `audio.rs`: non "quanto e
/// forte" ma dove sta rispetto al fondo e al picco di questa registrazione,
/// cosi il giudizio non cambia se il microfono e regolato alto o basso.
struct PauseTracker {
    levels: Vec<f32>,
    carry: Vec<i16>,
    threshold: Option<f32>,
    threshold_at: usize,
    silent_frames: usize,
}

impl PauseTracker {
    /// Quota del salto fra fondo e picco sotto cui un frame e silenzio. Piu
    /// bassa di quella che riconosce il parlato: qui un falso silenzio taglia
    /// una parola, la' un falso parlato non costa niente.
    const SILENCE_SHARE: f32 = 0.12;
    /// Prima di un secondo non c'e abbastanza audio per conoscere il fondo.
    const MIN_FRAMES: usize = 50;
    /// Ogni quanti frame si ricalcola la soglia.
    const REFRESH: usize = 25;

    fn new() -> Self {
        Self {
            levels: Vec::new(),
            carry: Vec::new(),
            threshold: None,
            threshold_at: 0,
            silent_frames: 0,
        }
    }

    fn push(&mut self, pcm: &[i16]) {
        self.carry.extend_from_slice(pcm);

        let whole = self.carry.len() / FRAME * FRAME;
        let frames: Vec<f32> = self.carry[..whole]
            .chunks(FRAME)
            .map(|frame| {
                let sum: f64 = frame
                    .iter()
                    .map(|sample| {
                        let value = *sample as f64 / i16::MAX as f64;
                        value * value
                    })
                    .sum();
                (sum / frame.len() as f64).sqrt() as f32
            })
            .collect();
        self.carry.drain(..whole);

        for level in frames {
            self.levels.push(level);

            if self.levels.len() >= Self::MIN_FRAMES
                && self.levels.len() - self.threshold_at >= Self::REFRESH
            {
                self.refresh_threshold();
            }

            match self.threshold {
                Some(threshold) if level <= threshold => self.silent_frames += 1,
                _ => self.silent_frames = 0,
            }
        }
    }

    fn refresh_threshold(&mut self) {
        let mut sorted = self.levels.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let floor = sorted[sorted.len() / 20];
        let peak = sorted[sorted.len() * 19 / 20];

        self.threshold = Some(floor + (peak - floor) * Self::SILENCE_SHARE);
        self.threshold_at = self.levels.len();
    }

    /// Da quanto dura il silenzio in corso. Zero se si sta parlando.
    fn silence_ms(&self) -> u64 {
        (self.silent_frames * 20) as u64
    }
}

/// Vero se il testo finisce dove finisce una frase.
///
/// I puntini e il trattino sono il modo in cui il modello segna una frase
/// sospesa o una parola tagliata: sono l'esatto contrario di un confine.
fn ends_a_sentence(text: &str) -> bool {
    let trimmed = text
        .trim_end()
        .trim_end_matches(|c| matches!(c, '"' | '\'' | '»' | '”' | ')'));

    if trimmed.ends_with("...") || trimmed.ends_with('…') {
        return false;
    }

    trimmed.ends_with(['.', '?', '!'])
}

fn join_segments(segments: &[String]) -> String {
    segments
        .iter()
        .map(|segment| segment.trim())
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn audio_message(pcm: &[i16], commit: bool) -> Message {
    let mut bytes = Vec::with_capacity(pcm.len() * 2);
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }

    let payload = serde_json::json!({
        "message_type": "input_audio_chunk",
        "audio_base_64": base64::engine::general_purpose::STANDARD.encode(bytes),
        "commit": commit,
        "sample_rate": SAMPLE_RATE,
    });

    Message::Text(payload.to_string().into())
}

/// L'audio che deve ancora partire al rilascio, pronto a portare la conferma.
///
/// La conferma viaggia dentro un pezzo di audio, quindi un pezzo ci deve
/// essere sempre. Due casi lo fanno mancare, e tutti e due sono normali:
/// l'ultima lettura del microfono ha gia spedito tutto, oppure una conferma
/// intermedia e partita un attimo prima del rilascio. Nel primo la conferma non
/// partiva affatto e si aspettava una risposta che nessuno aveva chiesto; nel
/// secondo il servizio chiude la sessione, perche vuole almeno 0,3 secondi di
/// audio nuovo. In entrambi si aggiunge silenzio, che non cambia il testo.
fn final_tail(recording: &[i16], sent: usize, segment: usize) -> Vec<i16> {
    let mut tail = recording
        .get(sent.min(recording.len())..)
        .unwrap_or_default()
        .to_vec();

    let pending = segment + tail.len();
    if pending < MIN_COMMIT {
        tail.resize(tail.len() + (MIN_COMMIT - pending), 0);
    }

    if tail.is_empty() {
        tail.resize(FRAME, 0);
    }

    tail
}

/// Spedisce l'audio a pezzi. La conferma, se chiesta, viaggia con l'ultimo.
async fn send_audio(socket: &mut Socket, pcm: &[i16], commit: bool) -> Result<(), String> {
    if pcm.is_empty() {
        return Ok(());
    }

    let chunks: Vec<&[i16]> = pcm.chunks(MAX_CHUNK).collect();
    let last = chunks.len() - 1;

    for (index, chunk) in chunks.into_iter().enumerate() {
        socket
            .send(audio_message(chunk, commit && index == last))
            .await
            .map_err(|error| format!("invio dell'audio fallito: {error}"))?;
    }

    Ok(())
}

async fn run<F>(
    options: Options,
    mut source: F,
    on_partial: Option<PartialSink>,
    mut control: mpsc::UnboundedReceiver<Control>,
) -> Result<LiveText, String>
where
    F: FnMut() -> Vec<i16> + Send + 'static,
{
    let mut socket = tokio::time::timeout(CONNECT_TIMEOUT, connect(&options))
        .await
        .map_err(|_| "ElevenLabs non ha risposto entro il tempo previsto.".to_string())??;

    let mut pauses = PauseTracker::new();
    // Quanti campioni della registrazione sono gia partiti: al rilascio la coda
    // comincia da qui.
    let mut sent = 0usize;
    // Lunghezza del segmento ancora da confermare.
    let mut segment = 0usize;
    let mut commits_sent = 0usize;
    let mut segments: Vec<String> = Vec::new();
    // Vero quando il modello ha appena chiuso una frase e da allora nessuno ha
    // ripreso a parlare.
    let mut sentence_closed = false;

    let mut ticker = tokio::time::interval(SEND_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let recording = loop {
        tokio::select! {
            _ = ticker.tick() => {
                let pcm = source();
                if pcm.is_empty() {
                    continue;
                }

                pauses.push(&pcm);
                sent += pcm.len();
                segment += pcm.len();

                if pauses.silence_ms() == 0 {
                    sentence_closed = false;
                }

                if segment > SEGMENT_HARD {
                    let _ = socket.close(None).await;
                    return Err(format!(
                        "nessuna pausa di fine frase entro {} secondi",
                        SEGMENT_HARD / SAMPLE_RATE
                    ));
                }

                let commit = segment >= SEGMENT_SOFT
                    && sentence_closed
                    && pauses.silence_ms() >= PAUSE_MS;

                send_audio(&mut socket, &pcm, commit).await?;

                if commit {
                    commits_sent += 1;
                    segment = 0;
                    sentence_closed = false;
                }
            }

            incoming = socket.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let Some(message) = parse(text.as_str()) else {
                            continue;
                        };

                        match message.message_type.as_str() {
                            "partial_transcript" => {
                                if pauses.silence_ms() >= PARTIAL_IN_PAUSE_MS
                                    && ends_a_sentence(&message.text)
                                {
                                    sentence_closed = true;
                                }

                                if let Some(sink) = &on_partial {
                                    sink(&message.text);
                                }
                            }
                            "committed_transcript" | "committed_transcript_with_timestamps" => {
                                segments.push(message.text);
                            }
                            _ if is_failure(&message) => return Err(failure_text(message)),
                            _ => {}
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        return Err("ElevenLabs ha chiuso la connessione durante la dettatura.".into())
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(format!("connessione interrotta: {error}")),
                }
            }

            command = control.recv() => {
                match command {
                    Some(Control::Finish(recording)) => break recording,
                    Some(Control::Abort) | None => {
                        let _ = socket.close(None).await;
                        return Err("dettatura annullata".into());
                    }
                }
            }
        }
    };

    // Il tasto e stato rilasciato: parte la coda e, con lei, l'ultima conferma.
    let tail = final_tail(&recording, sent, segment);

    if segment + tail.len() > SEGMENT_HARD + MIN_COMMIT {
        let _ = socket.close(None).await;
        return Err("segmento troppo lungo per una conferma sola".into());
    }

    send_audio(&mut socket, &tail, true).await?;
    commits_sent += 1;

    let released = Instant::now();
    let deadline = tokio::time::Instant::now() + FINAL_TIMEOUT;

    while segments.len() < commits_sent {
        let incoming = tokio::time::timeout_at(deadline, socket.next())
            .await
            .map_err(|_| "l'ultima conferma non è arrivata in tempo".to_string())?;

        match incoming {
            Some(Ok(Message::Text(text))) => {
                let Some(message) = parse(text.as_str()) else {
                    continue;
                };

                match message.message_type.as_str() {
                    "committed_transcript" | "committed_transcript_with_timestamps" => {
                        segments.push(message.text);
                    }
                    _ if is_failure(&message) => return Err(failure_text(message)),
                    _ => {}
                }
            }
            Some(Ok(Message::Close(_))) | None => {
                return Err("ElevenLabs ha chiuso la connessione prima dell'ultima conferma.".into())
            }
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(format!("connessione interrotta: {error}")),
        }
    }

    let wait_ms = released.elapsed().as_millis() as u64;
    let _ = socket.close(None).await;

    Ok(LiveText {
        text: join_segments(&segments),
        wait_ms,
        segments: segments.len(),
    })
}

#[derive(Deserialize)]
struct BatchResponse {
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct BatchErrorBody {
    detail: Option<BatchErrorDetail>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BatchErrorDetail {
    Structured { message: Option<String> },
    Plain(String),
}

/// Trascrive una registrazione intera.
///
/// E la strada di riserva: serve quando la sessione in tempo reale non parte,
/// cade, o la dettatura supera il limite senza una pausa buona. Piu lenta, due
/// secondi e mezzo per quaranta secondi di audio, ma vede tutto il discorso in
/// un colpo solo.
pub async fn transcribe_batch(wav: Vec<u8>, options: &Options) -> Result<String, Failure> {
    let key = options.api_key.trim();
    if key.is_empty() {
        return Err(Failure::permanent("Manca la chiave API di ElevenLabs."));
    }

    let part = reqwest::multipart::Part::bytes(wav)
        .file_name("dettatura.wav")
        .mime_str("audio/wav")
        .map_err(|error| Failure::permanent(error.to_string()))?;

    let mut form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model_id", BATCH_MODEL)
        // Senza questo il modello annota risate e rumori fra parentesi, che in
        // una dettatura finirebbero incollati nel testo.
        .text("tag_audio_events", "false")
        .text("timestamps_granularity", "none");

    let language = options.language.trim();
    if !language.is_empty() && language != "auto" {
        form = form.text("language_code", language.to_string());
    }

    if options.clean_fillers {
        form = form.text("no_verbatim", "true");
    }

    for term in &options.keyterms {
        form = form.text("keyterms", term.clone());
    }

    let client = reqwest::Client::builder()
        .connect_timeout(BATCH_CONNECT_TIMEOUT)
        .timeout(BATCH_TIMEOUT)
        .build()
        .map_err(|error| Failure::permanent(format!("client HTTP non creato: {error}")))?;

    let response = client
        .post(BATCH_URL)
        .header("xi-api-key", key)
        .multipart(form)
        .send()
        .await
        .map_err(|error| {
            log_debug(format!("scribe intero: richiesta non riuscita: {error}"));
            Failure::from_request(&error)
        })?;

    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = response.text().await.unwrap_or_default();

        let detail = serde_json::from_str::<BatchErrorBody>(&body)
            .ok()
            .and_then(|parsed| parsed.detail)
            .and_then(|detail| match detail {
                BatchErrorDetail::Structured { message } => message,
                BatchErrorDetail::Plain(message) => Some(message),
            });

        log_debug(format!(
            "scribe intero: risposta {status}: {}",
            detail.as_deref().unwrap_or("senza dettaglio")
        ));
        return Err(Failure::from_status(status, "ElevenLabs", detail));
    }

    let parsed: BatchResponse = response.json().await.map_err(|error| {
        log_debug(format!("scribe intero: risposta illeggibile: {error}"));
        Failure::transient("Trascrizione non riuscita")
    })?;

    Ok(parsed.text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(level: f32, frames: usize) -> Vec<i16> {
        let amplitude = (level * i16::MAX as f32) as i16;
        (0..frames * FRAME)
            .map(|index| if index % 2 == 0 { amplitude } else { -amplitude })
            .collect()
    }

    #[test]
    fn una_frase_chiusa_si_riconosce_dal_punto() {
        assert!(ends_a_sentence("Apri il file e rifai la build."));
        assert!(ends_a_sentence("Hai fatto il commit? "));
        assert!(ends_a_sentence("Ha detto \"va bene.\""));
    }

    /// I due casi visti dal vivo: a meta frase il modello scrive prima un
    /// trattino e poi, se la pausa dura, dei puntini. Nessuno dei due e un
    /// confine.
    #[test]
    fn una_frase_sospesa_non_e_un_confine() {
        assert!(!ends_a_sentence("Scrivi a Massimiliano che il deploy-"));
        assert!(!ends_a_sentence("e che domani..."));
        assert!(!ends_a_sentence("e che domani…"));
        assert!(!ends_a_sentence("Scrivi a Massimiliano che"));
        assert!(!ends_a_sentence(""));
    }

    #[test]
    fn la_pausa_si_misura_dopo_la_voce() {
        let mut pauses = PauseTracker::new();

        // Fondo di stanza, poi voce, poi di nuovo fondo: i livelli sono quelli
        // letti nel log di una dettatura vera.
        pauses.push(&tone(0.0011, 30));
        pauses.push(&tone(0.03, 120));
        assert_eq!(pauses.silence_ms(), 0);

        pauses.push(&tone(0.0011, 25));
        assert_eq!(pauses.silence_ms(), 500);

        pauses.push(&tone(0.03, 5));
        assert_eq!(pauses.silence_ms(), 0);
    }

    /// Lo stesso parlato registrato diciassette decibel piu piano deve dare lo
    /// stesso giudizio: la soglia segue la registrazione, non un numero fisso.
    #[test]
    fn la_pausa_non_dipende_dal_volume() {
        let mut pauses = PauseTracker::new();

        pauses.push(&tone(0.0003, 30));
        pauses.push(&tone(0.004, 120));
        pauses.push(&tone(0.0003, 20));

        assert_eq!(pauses.silence_ms(), 400);
    }

    /// I pezzi arrivano di misura qualunque: i frame si contano sul totale.
    #[test]
    fn i_pezzi_irregolari_non_perdono_campioni() {
        let mut intero = PauseTracker::new();
        let mut a_pezzi = PauseTracker::new();

        let mut audio = tone(0.0011, 30);
        audio.extend(tone(0.03, 100));
        audio.extend(tone(0.0011, 30));

        intero.push(&audio);
        for chunk in audio.chunks(1277) {
            a_pezzi.push(chunk);
        }

        assert_eq!(intero.levels.len(), a_pezzi.levels.len());
        assert_eq!(intero.silence_ms(), a_pezzi.silence_ms());
    }

    /// Il guasto trovato provando: dieci secondi di parlato, tutto gia spedito
    /// al momento del rilascio, e la conferma non partiva.
    #[test]
    fn la_conferma_ha_sempre_un_pezzo_su_cui_viaggiare() {
        let recording = vec![100i16; 10 * SAMPLE_RATE];

        let tail = final_tail(&recording, recording.len(), recording.len());

        assert!(!tail.is_empty());
        assert!(tail.iter().all(|sample| *sample == 0), "si aggiunge solo silenzio");
    }

    #[test]
    fn la_coda_e_quello_che_non_e_ancora_partito() {
        let recording: Vec<i16> = (0..SAMPLE_RATE as i16).collect();

        let tail = final_tail(&recording, SAMPLE_RATE - 800, SAMPLE_RATE - 800);

        assert_eq!(tail, recording[SAMPLE_RATE - 800..]);
    }

    /// Una conferma intermedia appena partita e poi il rilascio: restano cento
    /// millisecondi, e sotto i 0,3 secondi il servizio chiude la sessione.
    #[test]
    fn un_segmento_troppo_corto_viene_riempito_di_silenzio() {
        let recording = vec![100i16; 20 * SAMPLE_RATE];
        let sent = recording.len() - 1600;

        let tail = final_tail(&recording, sent, 0);

        assert_eq!(tail.len(), MIN_COMMIT);
        assert!(tail[..1600].iter().all(|sample| *sample == 100));
        assert!(tail[1600..].iter().all(|sample| *sample == 0));
    }

    #[test]
    fn i_segmenti_vuoti_non_lasciano_spazi() {
        let segments = vec![
            "Apri il file.".to_string(),
            String::new(),
            "  Poi rifai la build. ".to_string(),
        ];

        assert_eq!(join_segments(&segments), "Apri il file. Poi rifai la build.");
    }

    #[test]
    fn l_indirizzo_porta_lingua_termini_e_pulizia() {
        let url = live_url(&Options {
            api_key: "x".into(),
            language: "it".into(),
            keyterms: vec!["Claude Code".into(), "Groq".into()],
            clean_fillers: true,
        })
        .unwrap();

        assert!(url.contains("model_id=scribe_v3_live"));
        assert!(url.contains("language_code=it"));
        assert!(url.contains("no_verbatim=true"));
        assert!(url.contains("keyterms=Claude+Code") || url.contains("keyterms=Claude%20Code"));
        assert!(url.contains("keyterms=Groq"));
    }

    #[test]
    fn la_lingua_automatica_non_viene_dichiarata() {
        let url = live_url(&Options {
            api_key: "x".into(),
            language: "auto".into(),
            keyterms: Vec::new(),
            clean_fillers: false,
        })
        .unwrap();

        assert!(!url.contains("language_code"));
        assert!(!url.contains("no_verbatim"));
    }

    /// Prova dal vivo con un file al posto del microfono.
    ///
    ///   ELEVENLABS_API_KEY=... SCRIBE_WAV=frase.wav \
    ///     cargo test --lib scribe::tests::dal_vivo -- --ignored --nocapture
    ///
    /// Il file deve essere mono a 16 kHz. L'audio viene consegnato al ritmo
    /// reale, come farebbe il microfono, e la coda arriva con il rilascio.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "chiama il servizio vero"]
    async fn dal_vivo() {
        let key = std::env::var("ELEVENLABS_API_KEY").expect("ELEVENLABS_API_KEY");
        let path = std::env::var("SCRIBE_WAV").expect("SCRIBE_WAV");
        let keyterms: Vec<String> = std::env::var("SCRIBE_KEYTERMS")
            .unwrap_or_default()
            .split(',')
            .map(|term| term.trim().to_string())
            .filter(|term| !term.is_empty())
            .collect();

        let mut reader = hound::WavReader::open(&path).expect("wav leggibile");
        assert_eq!(reader.spec().sample_rate as usize, SAMPLE_RATE, "serve un wav a 16 kHz");
        assert_eq!(reader.spec().channels, 1, "serve un wav mono");
        let recording: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        let seconds = recording.len() as f64 / SAMPLE_RATE as f64;

        let options = Options {
            api_key: key,
            language: std::env::var("SCRIBE_LANGUAGE").unwrap_or_else(|_| "it".into()),
            keyterms,
            clean_fillers: true,
        };

        let started = Instant::now();
        let feed = recording.clone();
        let mut cursor = 0usize;

        let partials = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = partials.clone();

        let session = LiveSession::start(
            options.clone(),
            move || {
                let due = ((started.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as usize)
                    .min(feed.len());
                let chunk = feed[cursor.min(due)..due].to_vec();
                cursor = cursor.max(due);
                chunk
            },
            Some(Box::new(move |_text: &str| {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })),
        );

        tokio::time::sleep(Duration::from_secs_f64(seconds)).await;

        match session.finish(recording.clone()).await {
            Ok(live) => {
                println!(
                    "DAL VIVO  {seconds:.1} s di audio, attesa {} ms, {} segmenti, {} caratteri",
                    live.wait_ms,
                    live.segments,
                    live.text.chars().count()
                );
                println!("TESTO  {}", live.text);
                println!(
                    "PARZIALI  {}",
                    partials.load(std::sync::atomic::Ordering::SeqCst)
                );
                assert!(!live.text.trim().is_empty());
            }
            Err(error) => {
                println!("DAL VIVO  {seconds:.1} s di audio, streaming rinunciato: {error}");

                let wav = {
                    let mut buffer = std::io::Cursor::new(Vec::<u8>::new());
                    let mut writer = hound::WavWriter::new(
                        &mut buffer,
                        hound::WavSpec {
                            channels: 1,
                            sample_rate: SAMPLE_RATE as u32,
                            bits_per_sample: 16,
                            sample_format: hound::SampleFormat::Int,
                        },
                    )
                    .unwrap();
                    for sample in &recording {
                        writer.write_sample(*sample).unwrap();
                    }
                    writer.finalize().unwrap();
                    buffer.into_inner()
                };

                let batch_started = Instant::now();
                let text = transcribe_batch(wav, &options)
                    .await
                    .map_err(|failure| failure.message)
                    .expect("riserva");
                println!(
                    "RISERVA  attesa {} ms, {} caratteri",
                    batch_started.elapsed().as_millis(),
                    text.chars().count()
                );
                println!("TESTO  {text}");
                assert!(!text.trim().is_empty());
            }
        }
    }
}
