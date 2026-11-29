//! Cattura audio nativa per la dettatura su macOS.
//!
//! Il percorso via `MediaRecorder` non e praticabile qui: WKWebView nega
//! `getUserMedia` senza mostrare alcun dialogo, e anche funzionasse la registrazione
//! vivrebbe in una finestra nascosta, che il sistema rallenta.
//!
//! Registriamo in mono a 16 kHz, che e la frequenza a cui Whisper lavora davvero:
//! qualunque cosa in piu sarebbero byte catturati per essere ricampionati e buttati.

use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc, Mutex, OnceLock,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;

use crate::{
    logger::log_debug,
    resample::{Resampler, TARGET_RATE},
};

/// Frequenza di lavoro dei modelli di trascrizione.
const TARGET_SAMPLE_RATE: u32 = TARGET_RATE;
/// Oltre questa durata la registrazione si ferma da sola: un gesto rimasto premuto
/// per un incidente non deve riempire la memoria.
const MAX_RECORDING_SECONDS: usize = 300;
/// Riconosciuto dal frontend per mostrare un messaggio comprensibile invece dell'errore grezzo.
pub const SILENCE_ERROR: &str = "SILENCE";

/// Distinto dal silenzio: qui il microfono non ha consegnato niente, e il rimedio
/// per l'utente e un altro.
pub const DEAD_INPUT_ERROR: &str = "DEAD_INPUT";
/// Chiudere una registrazione che non c'e non e un guasto: capita quando si ripulisce
/// uno stato rimasto appeso.
pub const NO_RECORDING_ERROR: &str = "NO_RECORDING";

struct Recorder {
    /// Quello che consegna il microfono, alla sua frequenza e con i suoi canali.
    samples: Vec<f32>,
    resampler: Resampler,
    /// La parte gia portata a 16 kHz in mono. Cresce mentre si registra, cosi
    /// al rilascio resta da calcolare solo l'ultimo istante: su una dettatura da
    /// mezzo minuto, fare tutto alla fine aggiungerebbe quasi un decimo di
    /// secondo all'attesa.
    resampled: Vec<f32>,
}

impl Recorder {
    fn keep_up(&mut self) {
        self.resampler.advance(&self.samples, &mut self.resampled);
    }
}

static RECORDER: OnceLock<Mutex<Option<Recorder>>> = OnceLock::new();
static IS_RECORDING: AtomicBool = AtomicBool::new(false);
/// Livello audio corrente in millesimi: un intero atomico evita di prendere un lock
/// dal thread audio, dove ogni attesa si sente come un buco nella registrazione.
static AUDIO_LEVEL_MILLI: AtomicU32 = AtomicU32::new(0);

fn recorder_slot() -> &'static Mutex<Option<Recorder>> {
    RECORDER.get_or_init(|| Mutex::new(None))
}

/// Lo stream cpal non e Send: vive sul suo thread e viene fermato da li.
static STREAM_STOP: OnceLock<Mutex<Option<std::sync::mpsc::Sender<()>>>> = OnceLock::new();

fn stream_stop_slot() -> &'static Mutex<Option<std::sync::mpsc::Sender<()>>> {
    STREAM_STOP.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    /// WAV completo, pronto da caricare.
    pub wav: Vec<u8>,
    /// Gli stessi campioni del WAV, senza intestazione. Servono alla dettatura
    /// in tempo reale, che al rilascio deve spedire solo la coda non ancora
    /// partita.
    #[serde(skip)]
    pub pcm: Vec<i16>,
    pub duration_ms: u64,
    pub sample_count: usize,
}

fn write_level(level: f32) {
    AUDIO_LEVEL_MILLI.store((level.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
}

/// Media quadratica del blocco: e la misura che segue la voce, non i picchi isolati.
fn block_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }

    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum / samples.len() as f32).sqrt()
}

pub fn start_capture() -> Result<(), String> {
    // Se risulta gia in corso, la registrazione precedente non e stata chiusa come
    // doveva: puo succedere se un annullamento si incrocia con l'avvio. Restare
    // fermi qui bloccherebbe la dettatura per sempre, e l'utente vedrebbe solo un
    // gesto che ha smesso di funzionare. Meglio chiudere quella vecchia e ripartire.
    if IS_RECORDING.load(Ordering::SeqCst) {
        log_debug("cattura gia in corso all'avvio: chiudo la precedente e riparto");
        let _ = stop_capture();
    }

    IS_RECORDING.store(true, Ordering::SeqCst);

    // Senza permesso lo stream si apre lo stesso e consegna solo zeri: la dettatura
    // sembrerebbe funzionare e produrrebbe silenzio. Il dialogo va chiesto qui, al
    // primo uso reale del microfono, che e anche il momento in cui l'utente capisce perche.
    use crate::macos::permissions::{self, PermissionState};

    match permissions::request_microphone_blocking() {
        PermissionState::Granted => {}
        _ => {
            IS_RECORDING.store(false, Ordering::SeqCst);
            return Err("Accesso al microfono negato.".to_string());
        }
    }

    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();

    *stream_stop_slot()
        .lock()
        .map_err(|_| "lock dello stream audio compromesso".to_string())? = Some(stop_tx);

    std::thread::Builder::new()
        .name("macos-audio-capture".into())
        .spawn(move || {
            let host = cpal::default_host();

            let Some(device) = host.default_input_device() else {
                IS_RECORDING.store(false, Ordering::SeqCst);
                let _ = ready_tx.send(Err("Nessun microfono disponibile.".into()));
                return;
            };

            let config = match device.default_input_config() {
                Ok(config) => config,
                Err(error) => {
                    IS_RECORDING.store(false, Ordering::SeqCst);
                    let _ = ready_tx.send(Err(format!(
                        "Configurazione del microfono non leggibile: {error}"
                    )));
                    return;
                }
            };

            let device_name = device.name().unwrap_or_else(|_| "sconosciuto".into());
            let source_sample_rate = config.sample_rate().0;
            let source_channels = config.channels();
            let max_samples = MAX_RECORDING_SECONDS * source_sample_rate as usize;

            if let Ok(mut slot) = recorder_slot().lock() {
                *slot = Some(Recorder {
                    samples: Vec::with_capacity(source_sample_rate as usize * 8),
                    resampler: Resampler::new(source_sample_rate, source_channels),
                    resampled: Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 8),
                });
            }

            let error_flag = Arc::new(Mutex::new(None::<String>));
            let error_for_stream = error_flag.clone();

            let stream = device.build_input_stream(
                &config.config(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    write_level(block_level(data));

                    if let Ok(mut slot) = recorder_slot().lock() {
                        if let Some(recorder) = slot.as_mut() {
                            if recorder.samples.len() < max_samples {
                                recorder.samples.extend_from_slice(data);
                            }
                        }
                    }
                },
                move |error| {
                    log_debug(format!("errore dello stream audio: {error}"));
                    if let Ok(mut slot) = error_for_stream.lock() {
                        *slot = Some(error.to_string());
                    }
                },
                None,
            );

            let stream = match stream {
                Ok(stream) => stream,
                Err(error) => {
                    IS_RECORDING.store(false, Ordering::SeqCst);
                    let _ = ready_tx.send(Err(format!("Microfono non accessibile: {error}")));
                    return;
                }
            };

            if let Err(error) = stream.play() {
                IS_RECORDING.store(false, Ordering::SeqCst);
                let _ = ready_tx.send(Err(format!("Avvio della registrazione fallito: {error}")));
                return;
            }

            log_debug(format!(
                "cattura audio avviata: {device_name}, {source_sample_rate} Hz, {source_channels} canali"
            ));
            let _ = ready_tx.send(Ok(()));

            // Lo stream resta vivo finche non arriva lo stop: uscire da qui lo chiuderebbe.
            let _ = stop_rx.recv();
            drop(stream);
            write_level(0.0);
            log_debug("cattura audio terminata");
        })
        .map_err(|error| error.to_string())?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(result) => result,
        Err(_) => {
            IS_RECORDING.store(false, Ordering::SeqCst);
            Err("Il microfono non ha risposto entro il tempo previsto.".into())
        }
    }
}

/// Riconosce la presenza di parlato distinguendolo dal rumore di fondo.
///
/// Il criterio non e "quanto e forte" ma "quanto e strutturato": il rumore di una
/// stanza ha un'energia piatta e continua, la voce alterna sillabe e pause, quindi
/// produce frame nettamente piu energici del proprio fondo.
///
/// La prima versione diceva questo nel commento e faceva un'altra cosa nel codice.
/// La soglia era `max(fondo * 3, 0.02)`, e siccome il fondo di una stanza normale
/// sta sotto 0.002, quel massimo era **sempre** vinto dallo 0.02 assoluto. Restava
/// quindi un giudizio sul volume travestito da giudizio sulla struttura, e si
/// vedeva appena l'ingresso veniva attenuato: registrazioni con fondo 0.0003,
/// diciassette decibel sotto il normale, perdevano quasi tutta la voce sotto
/// soglia e venivano rifiutate mentre l'utente stava parlando.
///
/// Adesso la struttura la misura il rapporto fra il novantacinquesimo percentile e
/// il quinto. Il rumore di stanza e piatto e ha un rapporto vicino a due; la voce,
/// a qualunque volume la si registri, ne ha almeno dieci. Questo giudizio non
/// cambia se l'ingresso viene alzato o abbassato, che e esattamente la proprieta
/// che mancava.
fn analyze_input(samples: &[f32]) -> InputVerdict {
    const FRAME: usize = TARGET_SAMPLE_RATE as usize / 50; // 20 ms
    const MIN_SPEECH_FRAMES: usize = 8; // circa 160 ms di voce

    /// Quante volte il picco deve superare il fondo perche il segnale abbia la
    /// dinamica della voce e non quella di una stanza vuota.
    ///
    /// Misurato sul posto: stanza silenziosa 2.5x, voce normale 28x, voce
    /// registrata molto piano 5.2x. Il valore sta sotto quest'ultima perche una
    /// voce debole e comunque una voce, e il silenzio viene gia fermato dal
    /// controllo sul picco: le due prove non devono reggersi sulla stessa soglia.
    const MIN_DYNAMIC_RANGE: f32 = 4.0;

    /// Sotto questo picco non c'e voce nemmeno sussurrata: il microfono non sta
    /// consegnando niente di utile. Molto piu basso del vecchio 0.02, perche qui
    /// serve solo a escludere il silenzio digitale, non a giudicare il volume.
    const DEAD_INPUT_PEAK: f32 = 0.004;

    /// Sotto questo picco qualcosa si sente, ma non e chi sta dettando.
    ///
    /// Il numero viene da 3.325 dettature vere lette nel log. Il 99% ha un
    /// picco sopra 0,018; la piu debole di quelle con un testo vero, detta
    /// sottovoce all'una di notte, sta a 0,010. Sotto 0,008 ce ne sono nove, e
    /// nessuna era parlato: sette sono "Grazie.", la frase che Whisper inventa
    /// sul silenzio, finita incollata in mezzo al lavoro dell'utente. Con
    /// Scribe la frase inventata cambia ("Che bel time. Io vado a letto.", da
    /// una stanza con un suono lontano a 0,0042) ma il difetto e lo stesso.
    ///
    /// E un giudizio sul volume, e il commento qui sopra spiega perche un
    /// giudizio cosi non basta da solo. Resta pero l'unico che distingue una
    /// voce lontana da chi ha il microfono davanti: per struttura sono
    /// identiche, tutte e due parlato. Sta molto sotto il volume a cui si detta
    /// davvero, e chi viene fermato qui vede "Non ho sentito niente", che e
    /// meglio di una frase mai detta incollata nel testo.
    const FAINT_PEAK: f32 = 0.008;

    if samples.len() < FRAME * 4 {
        return InputVerdict::TooShort;
    }

    let mut levels: Vec<f32> = samples.chunks(FRAME).map(block_level).collect();

    if levels.len() < 4 {
        return InputVerdict::TooShort;
    }

    let mut sorted = levels.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // Percentili invece di minimo e massimo: un singolo frame vuoto o un colpo
    // sul tavolo non devono decidere per l'intera registrazione.
    let noise_floor = sorted[sorted.len() / 20];
    let peak = sorted[sorted.len() * 19 / 20];

    let dynamic_range = if noise_floor > 0.0 {
        peak / noise_floor
    } else if peak > 0.0 {
        // Fondo esattamente zero: il segnale e stato azzerato, non registrato in
        // una stanza silenziosa. Se qualcosa emerge comunque, la dinamica c'e.
        f32::INFINITY
    } else {
        0.0
    };

    // La soglia sta fra il fondo e il picco, non a un livello deciso in anticipo.
    let threshold = noise_floor + (peak - noise_floor) * 0.30;
    let speech_frames = levels.drain(..).filter(|level| *level > threshold).count();

    log_debug(format!(
        "analisi parlato: fondo {noise_floor:.4}, picco {peak:.4}, dinamica {dynamic_range:.1}x, soglia {threshold:.4}, frame attivi {speech_frames}"
    ));

    if peak < DEAD_INPUT_PEAK {
        return InputVerdict::DeadInput;
    }

    if peak < FAINT_PEAK {
        return InputVerdict::NoSpeech;
    }

    if dynamic_range >= MIN_DYNAMIC_RANGE && speech_frames >= MIN_SPEECH_FRAMES {
        InputVerdict::Speech
    } else {
        InputVerdict::NoSpeech
    }
}

/// Cosa e stato registrato davvero.
///
/// Erano tutti "nessun parlato rilevato", e mandavano l'utente a cercare nel posto
/// sbagliato: un microfono che non consegna audio e un problema diverso da una
/// stanza in cui nessuno ha parlato, e si risolve in modo diverso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputVerdict {
    Speech,
    NoSpeech,
    /// Il microfono ha consegnato silenzio digitale: non e l'utente a essere
    /// stato zitto, e l'ingresso a non aver funzionato.
    DeadInput,
    TooShort,
}

fn to_pcm16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

/// Quello che il microfono ha registrato dall'ultima lettura, gia a 16 kHz.
///
/// `cursor` e il numero di campioni gia consegnati e lo aggiorna chi chiama.
/// Senza registrazione in corso restituisce niente: la coda la porta il
/// risultato di `stop_capture`, che esce dallo stesso ricampionatore e quindi
/// si attacca a questi campioni senza un salto.
pub fn drain_pcm16(cursor: &mut usize) -> Vec<i16> {
    let Ok(mut slot) = recorder_slot().lock() else {
        return Vec::new();
    };
    let Some(recorder) = slot.as_mut() else {
        return Vec::new();
    };

    recorder.keep_up();

    let start = (*cursor).min(recorder.resampled.len());
    let output: Vec<i16> = recorder.resampled[start..]
        .iter()
        .map(|sample| to_pcm16(*sample))
        .collect();
    *cursor = recorder.resampled.len();

    output
}

/// Porta avanti il ricampionamento anche quando nessuno sta leggendo.
///
/// Con il motore in tempo reale lo fa gia chi spedisce l'audio. Con gli altri
/// non lo farebbe nessuno fino al rilascio, e il conto arriverebbe tutto li.
pub fn keep_up() {
    if let Ok(mut slot) = recorder_slot().lock() {
        if let Some(recorder) = slot.as_mut() {
            recorder.keep_up();
        }
    }
}

fn encode_wav(samples: &[i16]) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut buffer = std::io::Cursor::new(Vec::<u8>::new());
    {
        let mut writer =
            hound::WavWriter::new(&mut buffer, spec).map_err(|error| error.to_string())?;

        for sample in samples {
            writer
                .write_sample(*sample)
                .map_err(|error| error.to_string())?;
        }

        writer.finalize().map_err(|error| error.to_string())?;
    }

    Ok(buffer.into_inner())
}

pub fn stop_capture() -> Result<CaptureResult, String> {
    IS_RECORDING.store(false, Ordering::SeqCst);

    if let Ok(mut slot) = stream_stop_slot().lock() {
        if let Some(sender) = slot.take() {
            let _ = sender.send(());
        }
    }

    let mut recorder = recorder_slot()
        .lock()
        .map_err(|_| "lock del registratore compromesso".to_string())?
        .take()
        .ok_or_else(|| NO_RECORDING_ERROR.to_string())?;

    recorder
        .resampler
        .finish(&recorder.samples, &mut recorder.resampled);
    let resampled = recorder.resampled;
    let duration_ms = (resampled.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;

    // Whisper non restituisce una stringa vuota quando non c'e parlato: inventa.
    // Su due secondi di stanza vuota ha prodotto "Grazie a tutti." e "Che pizzaiolo
    // vuoi?", e quel testo sarebbe finito incollato. Il picco da solo non basta a
    // distinguerli, perche il rumore di una stanza normale lo supera.
    match analyze_input(&resampled) {
        InputVerdict::Speech => {}
        InputVerdict::DeadInput => {
            log_debug("registrazione scartata: il microfono non ha consegnato audio");
            return Err(DEAD_INPUT_ERROR.to_string());
        }
        InputVerdict::NoSpeech | InputVerdict::TooShort => {
            log_debug("registrazione scartata: nessun parlato rilevato");
            return Err(SILENCE_ERROR.to_string());
        }
    }

    let pcm: Vec<i16> = resampled.iter().map(|sample| to_pcm16(*sample)).collect();
    let wav = encode_wav(&pcm)?;

    log_debug(format!(
        "cattura chiusa: {} campioni, {duration_ms} ms, {} byte",
        resampled.len(),
        wav.len()
    ));

    Ok(CaptureResult {
        wav,
        pcm,
        duration_ms,
        sample_count: resampled.len(),
    })
}



/// Il nome del microfono che il sistema consegna adesso.
///
/// La finestra mostrava un elenco di microfoni fra cui scegliere, ma la scelta
/// non arrivava mai qui: si registra sempre da quello predefinito del sistema.
/// Meglio dire qual e che offrire una scelta finta.
#[tauri::command]
pub fn current_microphone() -> Option<String> {
    cpal::default_host()
        .default_input_device()
        .and_then(|device| device.name().ok())
}

/// Livello corrente per la forma d'onda, gia normalizzato fra 0 e 1.
#[tauri::command]
pub fn get_audio_level() -> f64 {
    AUDIO_LEVEL_MILLI.load(Ordering::Relaxed) as f64 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Genera un segnale a frame, dato il livello di ciascuno.
    fn segnale(livelli: &[f32], frame_per_livello: usize) -> Vec<f32> {
        let frame = TARGET_SAMPLE_RATE as usize / 50;
        let mut out = Vec::new();

        for livello in livelli {
            for _ in 0..frame_per_livello {
                // Onda quadra al livello richiesto: block_level misura l'energia,
                // quindi la forma non conta, conta l'ampiezza.
                for i in 0..frame {
                    out.push(if i % 2 == 0 { *livello } else { -*livello });
                }
            }
        }

        out
    }

    /// I valori vengono da registrazioni vere, lette nel log dell'app.
    /// Stanza normale con voce: fondo 0.0016, frame attivi 129 su una soglia 0.02.
    #[test]
    fn la_voce_in_una_stanza_normale_viene_riconosciuta() {
        let mut livelli = vec![0.0016; 40];
        livelli.extend(std::iter::repeat(0.06).take(30));
        livelli.extend(std::iter::repeat(0.0016).take(20));

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::Speech);
    }

    /// Il caso che ha fatto scattare questa riscrittura: stesso parlato, ingresso
    /// attenuato di diciassette decibel. Fondo 0.0003, picco ben sotto il vecchio
    /// 0.02 assoluto. Prima veniva rifiutato mentre l'utente stava parlando.
    #[test]
    fn la_voce_registrata_piano_viene_comunque_riconosciuta() {
        let mut livelli = vec![0.0003; 40];
        livelli.extend(std::iter::repeat(0.012).take(30));
        livelli.extend(std::iter::repeat(0.0003).take(20));

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::Speech);
    }

    /// Rumore di stanza piatto: nessuna dinamica, va rifiutato comunque, altrimenti
    /// Whisper inventa. Su due secondi di stanza vuota ha prodotto "Grazie a tutti."
    #[test]
    fn il_rumore_di_stanza_non_e_parlato() {
        // Ampiezza piu che sufficiente in assoluto, ma piatta.
        let livelli: Vec<f32> = (0..90).map(|i| 0.010 + (i % 3) as f32 * 0.0015).collect();

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::NoSpeech);
    }

    /// Una voce con poco stacco dal fondo: dinamica 5,2x, misurata sul posto.
    /// Con la prima soglia a 6x veniva rifiutata per un soffio, ed era parlato
    /// vero. I livelli sono quelli di allora raddoppiati, perche a quel volume
    /// oggi la fermerebbe la soglia dei suoni lontani: qui si prova lo stacco.
    #[test]
    fn una_voce_con_poco_stacco_resta_parlato() {
        let mut livelli = vec![0.0026; 40];
        livelli.extend(std::iter::repeat(0.0134).take(35));
        livelli.extend(std::iter::repeat(0.0026).take(15));

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::Speech);
    }

    /// I due casi veri da cui viene la soglia: un colpo sul tasto che Whisper
    /// ha trascritto "Grazie." (picco 0,0062) e una voce lontana che Scribe ha
    /// trascritto con una frase intera (picco 0,0042). Hanno la struttura del
    /// parlato, stacco compreso, ma nessuno stava dettando.
    #[test]
    fn un_suono_lontano_non_e_una_dettatura() {
        for (fondo, picco) in [(0.0013, 0.0062), (0.0003, 0.0042), (0.0001, 0.0067)] {
            let mut livelli = vec![fondo; 60];
            livelli.extend(std::iter::repeat(picco).take(55));
            livelli.extend(std::iter::repeat(fondo).take(15));

            assert_eq!(
                analyze_input(&segnale(&livelli, 1)),
                InputVerdict::NoSpeech,
                "fondo {fondo}, picco {picco}"
            );
        }
    }

    /// La dettatura vera piu debole trovata nel log: sottovoce, di notte,
    /// picco 0,0101 su un fondo di 0,0012. Deve continuare a passare.
    #[test]
    fn la_voce_piu_bassa_mai_dettata_passa_ancora() {
        let mut livelli = vec![0.0012; 40];
        livelli.extend(std::iter::repeat(0.0101).take(60));
        livelli.extend(std::iter::repeat(0.0012).take(20));

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::Speech);
    }

    /// Microfono che non consegna niente: va distinto dal silenzio, perche il
    /// rimedio per l'utente e diverso.
    #[test]
    fn il_silenzio_digitale_e_un_ingresso_morto() {
        let livelli = vec![0.00002; 90];

        assert_eq!(analyze_input(&segnale(&livelli, 1)), InputVerdict::DeadInput);
    }

    /// Il nome che la finestra mostra come "microfono in uso".
    ///
    ///   cargo test --lib audio::tests::il_microfono -- --ignored --nocapture
    #[test]
    #[ignore = "dipende dal computer su cui gira"]
    fn il_microfono_in_uso_ha_un_nome() {
        let nome = current_microphone();
        println!("MICROFONO  {nome:?}");
        assert!(nome.is_some_and(|nome| !nome.trim().is_empty()));
    }

    #[test]
    fn una_registrazione_troppo_corta_non_viene_giudicata() {
        assert_eq!(analyze_input(&[0.0; 100]), InputVerdict::TooShort);
    }
}
