//! Client Groq nativo: trascrizione e riscrittura.
//!
//! Sta in Rust e non nella webview per una ragione precisa. L'orchestrazione
//! viveva nella finestra delle impostazioni, che durante l'uso normale e chiusa,
//! e una WKWebView non visibile su macOS non ha garanzie di temporizzazione: il
//! sistema puo fermare le animazioni e diluire i timer. Il percorso critico di
//! un'app di dettatura non puo dipendere da un componente che il sistema
//! operativo considera, giustamente, non urgente.

use std::time::Duration;

use serde::Deserialize;

use crate::{failure::Failure, logger::log_debug};

const BASE_URL: &str = "https://api.groq.com/openai/v1";

/// Oltre questo tempo la dettatura ha gia perso il suo scopo: meglio dirlo che
/// lasciare la pill a girare a vuoto.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Senza rete la connessione non parte: lo si scopre subito, non allo scadere
/// del tempo massimo.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);



fn client() -> Result<reqwest::Client, Failure> {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| Failure::permanent(format!("client HTTP non creato: {error}")))
}

#[derive(Deserialize)]
struct TranscriptionResponse {
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct ApiErrorBody {
    error: Option<ApiErrorDetail>,
}

#[derive(Deserialize)]
struct ApiErrorDetail {
    message: Option<String>,
}

/// Estrae il messaggio che Groq mette nel corpo. Lo status da solo dice
/// "400 Bad Request", che all'utente non spiega niente.
async fn describe_error(response: reqwest::Response) -> Failure {
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();

    let detail = serde_json::from_str::<ApiErrorBody>(&body)
        .ok()
        .and_then(|parsed| parsed.error)
        .and_then(|detail| detail.message);

    log_debug(format!(
        "groq: risposta {status}: {}",
        detail.as_deref().unwrap_or("senza dettaglio")
    ));

    Failure::from_status(status, "Groq", detail)
}

pub async fn transcribe(
    wav: Vec<u8>,
    api_key: &str,
    model: &str,
    language: &str,
) -> Result<String, Failure> {
    let part = reqwest::multipart::Part::bytes(wav)
        .file_name("dettatura.wav")
        // Groq riconosce il formato dall'estensione e dal tipo dichiarato: uno
        // dei due sbagliato fa rifiutare un audio perfettamente valido.
        .mime_str("audio/wav")
        .map_err(|error| Failure::permanent(error.to_string()))?;

    let mut form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", model.to_string())
        .text("response_format", "verbose_json");

    if !language.is_empty() && language != "auto" {
        form = form.text("language", language.to_string());
    }

    let response = client()?
        .post(format!("{BASE_URL}/audio/transcriptions"))
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .map_err(|error| {
            log_debug(format!("groq: richiesta non riuscita: {error}"));
            Failure::from_request(&error)
        })?;

    if !response.status().is_success() {
        return Err(describe_error(response).await);
    }

    let parsed: TranscriptionResponse = response.json().await.map_err(|error| {
        log_debug(format!("groq: risposta illeggibile: {error}"));
        Failure::transient("Trascrizione non riuscita")
    })?;

    Ok(parsed.text.trim().to_string())
}
