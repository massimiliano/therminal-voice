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

use crate::logger::log_debug;

/// Frequenza di lavoro di Whisper.
const TARGET_SAMPLE_RATE: u32 = 16_000;
/// Oltre questa durata la registrazione si ferma da sola: un gesto rimasto premuto
/// per un incidente non deve riempire la memoria.
const MAX_RECORDING_SECONDS: usize = 300;
/// Riconosciuto dal frontend per mostrare un messaggio comprensibile invece dell'errore grezzo.
pub const SILENCE_ERROR: &str = "SILENCE";
/// Chiudere una registrazione che non c'e non e un guasto: capita quando si ripulisce
/// uno stato rimasto appeso.
pub const NO_RECORDING_ERROR: &str = "NO_RECORDING";

struct Recorder {
    samples: Vec<f32>,
    source_sample_rate: u32,
    source_channels: u16,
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

            let source_sample_rate = config.sample_rate().0;
            let source_channels = config.channels();
            let max_samples = MAX_RECORDING_SECONDS * source_sample_rate as usize;

            if let Ok(mut slot) = recorder_slot().lock() {
                *slot = Some(Recorder {
                    samples: Vec::with_capacity(source_sample_rate as usize * 8),
                    source_sample_rate,
                    source_channels,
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
                "cattura audio avviata: {source_sample_rate} Hz, {source_channels} canali"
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

/// Da piu canali a mono: la media dei canali conserva la voce meglio dello scarto
/// di tutti i canali tranne il primo, quando il microfono e in stereo.
fn downmix_to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }

    let channels = channels as usize;
    samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Ricampionamento lineare verso 16 kHz. Per il parlato e sufficiente: la banda utile
/// sta sotto gli 8 kHz e Whisper riceve comunque cio che si aspetta.
fn resample_to_target(samples: &[f32], source_rate: u32) -> Vec<f32> {
    if source_rate == TARGET_SAMPLE_RATE || samples.is_empty() {
        return samples.to_vec();
    }

    let ratio = TARGET_SAMPLE_RATE as f64 / source_rate as f64;
    let output_len = ((samples.len() as f64) * ratio).round() as usize;
    let mut output = Vec::with_capacity(output_len);

    for index in 0..output_len {
        let position = index as f64 / ratio;
        let left = position.floor() as usize;
        let right = (left + 1).min(samples.len() - 1);
        let fraction = (position - left as f64) as f32;
        output.push(samples[left] * (1.0 - fraction) + samples[right] * fraction);
    }

    output
}

/// Riconosce la presenza di parlato distinguendolo dal rumore di fondo.
///
/// Il criterio non e "quanto e forte" ma "quanto e strutturato": il rumore di una
/// stanza ha un'energia piatta e continua, la voce alterna sillabe e pause, quindi
/// produce frame nettamente piu energici del proprio fondo. Confrontare ogni frame
/// con il fondo stimato funziona sia in una stanza silenziosa sia in un bar.
fn contains_speech(samples: &[f32]) -> bool {
    const FRAME: usize = TARGET_SAMPLE_RATE as usize / 50; // 20 ms
    const MIN_SPEECH_FRAMES: usize = 8; // circa 160 ms di voce
    const NOISE_MULTIPLIER: f32 = 3.0;
    /// Sotto questo livello non c'e voce nemmeno sussurrata, per quanto sia
    /// silenziosa la stanza attorno.
    const ABSOLUTE_FLOOR: f32 = 0.02;

    if samples.len() < FRAME * 4 {
        return false;
    }

    let mut frame_levels: Vec<f32> = samples.chunks(FRAME).map(block_level).collect();

    if frame_levels.len() < 4 {
        return false;
    }

    // Il fondo si stima dal quinto percentile: prendere il minimo assoluto lo
    // renderebbe ostaggio di un singolo frame vuoto.
    let mut sorted = frame_levels.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let noise_floor = sorted[sorted.len() / 20];
    let threshold = (noise_floor * NOISE_MULTIPLIER).max(ABSOLUTE_FLOOR);

    let speech_frames = frame_levels
        .drain(..)
        .filter(|level| *level > threshold)
        .count();

    log_debug(format!(
        "analisi parlato: fondo {noise_floor:.4}, soglia {threshold:.4}, frame attivi {speech_frames}"
    ));

    speech_frames >= MIN_SPEECH_FRAMES
}

fn encode_wav(samples: &[f32]) -> Result<Vec<u8>, String> {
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
            let clamped = sample.clamp(-1.0, 1.0);
            writer
                .write_sample((clamped * i16::MAX as f32) as i16)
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

    let recorder = recorder_slot()
        .lock()
        .map_err(|_| "lock del registratore compromesso".to_string())?
        .take()
        .ok_or_else(|| NO_RECORDING_ERROR.to_string())?;

    let mono = downmix_to_mono(&recorder.samples, recorder.source_channels);
    let resampled = resample_to_target(&mono, recorder.source_sample_rate);
    let duration_ms = (resampled.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;

    // Whisper non restituisce una stringa vuota quando non c'e parlato: inventa.
    // Su due secondi di stanza vuota ha prodotto "Grazie a tutti." e "Che pizzaiolo
    // vuoi?", e quel testo sarebbe finito incollato. Il picco da solo non basta a
    // distinguerli, perche il rumore di una stanza normale lo supera.
    if !contains_speech(&resampled) {
        log_debug("registrazione scartata: nessun parlato rilevato");
        return Err(SILENCE_ERROR.to_string());
    }

    let wav = encode_wav(&resampled)?;

    log_debug(format!(
        "cattura chiusa: {} campioni, {duration_ms} ms, {} byte",
        resampled.len(),
        wav.len()
    ));

    Ok(CaptureResult {
        wav,
        duration_ms,
        sample_count: resampled.len(),
    })
}

/// Asincrono e su un thread apposito: la prima volta qui dentro si aspetta che
/// l'utente risponda alla richiesta del microfono, e bloccare un thread del runtime
/// significherebbe fermare anche la consegna degli eventi, lasciando la dettatura
/// appesa a meta.
#[tauri::command]
pub async fn start_audio_capture() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(start_capture)
        .await
        .map_err(|error| error.to_string())?
}

/// Restituisce il WAV come binario grezzo. Passarlo come array JSON significherebbe
/// serializzare centinaia di migliaia di numeri a ogni dettatura, e si sentirebbe.
#[tauri::command]
pub fn stop_audio_capture() -> Result<tauri::ipc::Response, String> {
    let result = stop_capture()?;
    Ok(tauri::ipc::Response::new(result.wav))
}

/// Livello corrente per la forma d'onda, gia normalizzato fra 0 e 1.
#[tauri::command]
pub fn get_audio_level() -> f64 {
    AUDIO_LEVEL_MILLI.load(Ordering::Relaxed) as f64 / 1000.0
}
