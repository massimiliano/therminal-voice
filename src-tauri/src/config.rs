//! Lettura delle impostazioni dal lato nativo.
//!
//! Finche la pipeline viveva nella webview, le impostazioni le leggeva React e le
//! passava a ogni chiamata. Ora che il percorso critico e in Rust, deve poterle
//! leggere da solo: il coordinatore non puo dipendere da una finestra che
//! potrebbe essere chiusa.

use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "settings.json";

/// Limiti del servizio per i termini in una sessione in tempo reale: cento
/// termini, mille caratteri in tutto. Cinquanta per termine e il limite della
/// trascrizione di riserva, che riceve la stessa lista.
const MAX_KEYTERMS: usize = 100;
const MAX_KEYTERM_CHARS: usize = 50;
const MAX_KEYTERMS_TOTAL_CHARS: usize = 1000;

/// Chi trascrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// ElevenLabs Scribe in tempo reale, con la trascrizione intera di riserva.
    ElevenLabs,
    /// Groq Whisper, tutto insieme al rilascio. Era l'unico motore fino alla
    /// 0.1.13.
    Groq,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub engine: Engine,
    pub elevenlabs_api_key: String,
    pub keyterms: Vec<String>,
    pub clean_fillers: bool,
    /// Mostra nella pill le ultime parole riconosciute mentre si parla.
    pub live_text: bool,
    pub groq_api_key: String,
    pub whisper_model: String,
    pub language: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine: Engine::ElevenLabs,
            elevenlabs_api_key: String::new(),
            keyterms: Vec::new(),
            clean_fillers: true,
            live_text: true,
            groq_api_key: String::new(),
            whisper_model: "whisper-large-v3-turbo".to_string(),
            language: "it".to_string(),
        }
    }
}

impl Config {
    /// La chiave del motore scelto. Vuota significa che la dettatura non puo
    /// partire, ed e quello che la pill deve dire.
    pub fn active_key(&self) -> &str {
        match self.engine {
            Engine::ElevenLabs => self.elevenlabs_api_key.trim(),
            Engine::Groq => self.groq_api_key.trim(),
        }
    }
}

fn read_string(store: &tauri_plugin_store::Store<tauri::Wry>, key: &str) -> Option<String> {
    match store.get(key) {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value),
        _ => None,
    }
}

/// Decide il motore quando l'utente non l'ha mai scelto.
///
/// Chi arriva dalla versione che conosceva solo Groq ha una chiave Groq e
/// nessuna preferenza salvata: spostarlo d'ufficio su un motore di cui non ha
/// la chiave gli spegnerebbe l'app a un aggiornamento. Resta su Groq finche non
/// inserisce una chiave ElevenLabs, e da li in poi passa al tempo reale.
pub fn resolve_engine(stored: Option<&str>, elevenlabs_key: &str, groq_key: &str) -> Engine {
    match stored.map(str::trim) {
        Some("elevenlabs") => Engine::ElevenLabs,
        Some("groq") => Engine::Groq,
        _ if !elevenlabs_key.trim().is_empty() => Engine::ElevenLabs,
        _ if !groq_key.trim().is_empty() => Engine::Groq,
        _ => Engine::ElevenLabs,
    }
}

/// Dal testo libero delle impostazioni alla lista che il servizio accetta.
///
/// Un termine per riga, o separati da virgola. Quello che eccede i limiti viene
/// lasciato fuori in silenzio invece di far fallire la sessione: una lista
/// troppo lunga non deve costare la dettatura.
pub fn parse_keyterms(raw: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut total = 0usize;

    for candidate in raw.split(['\n', ',', ';']) {
        let term = candidate.split_whitespace().collect::<Vec<_>>().join(" ");
        let length = term.chars().count();

        if term.is_empty() || length > MAX_KEYTERM_CHARS {
            continue;
        }

        if terms.iter().any(|known| known.eq_ignore_ascii_case(&term)) {
            continue;
        }

        if terms.len() >= MAX_KEYTERMS || total + length > MAX_KEYTERMS_TOTAL_CHARS {
            break;
        }

        total += length;
        terms.push(term);
    }

    terms
}

pub fn load(app: &AppHandle) -> Config {
    let mut config = Config::default();

    let Ok(store) = app.store(STORE_FILE) else {
        return config;
    };

    if let Some(value) = read_string(&store, "apiKey") {
        config.groq_api_key = value;
    }
    if let Some(value) = read_string(&store, "elevenLabsApiKey") {
        config.elevenlabs_api_key = value;
    }
    if let Some(value) = read_string(&store, "whisperModel") {
        config.whisper_model = value;
    }
    if let Some(value) = read_string(&store, "language") {
        config.language = value;
    }
    if let Some(value) = read_string(&store, "keyterms") {
        config.keyterms = parse_keyterms(&value);
    }
    if let Some(Value::Bool(value)) = store.get("cleanFillers") {
        config.clean_fillers = value;
    }
    if let Some(Value::Bool(value)) = store.get("liveText") {
        config.live_text = value;
    }

    config.engine = resolve_engine(
        read_string(&store, "engine").as_deref(),
        &config.elevenlabs_api_key,
        &config.groq_api_key,
    );

    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_ha_solo_groq_resta_su_groq() {
        assert_eq!(resolve_engine(None, "", "gsk_x"), Engine::Groq);
    }

    #[test]
    fn una_chiave_elevenlabs_porta_al_tempo_reale() {
        assert_eq!(resolve_engine(None, "sk_x", "gsk_x"), Engine::ElevenLabs);
        assert_eq!(resolve_engine(None, "", ""), Engine::ElevenLabs);
    }

    #[test]
    fn la_scelta_esplicita_vince_sempre() {
        assert_eq!(resolve_engine(Some("groq"), "sk_x", "gsk_x"), Engine::Groq);
        assert_eq!(resolve_engine(Some("elevenlabs"), "", "gsk_x"), Engine::ElevenLabs);
    }

    #[test]
    fn i_termini_si_leggono_per_riga_o_per_virgola() {
        assert_eq!(
            parse_keyterms("Claude Code\nGroq,  Vercel ;\n\n  Therminal   Voice "),
            vec!["Claude Code", "Groq", "Vercel", "Therminal Voice"]
        );
    }

    #[test]
    fn i_doppioni_e_i_termini_troppo_lunghi_restano_fuori() {
        let lungo = "x".repeat(51);
        assert_eq!(parse_keyterms(&format!("Groq\ngroq\n{lungo}\nVercel")), vec!["Groq", "Vercel"]);
    }

    #[test]
    fn la_lista_rispetta_i_limiti_del_servizio() {
        let tanti: String = (0..300).map(|i| format!("termine{i:04}\n")).collect();
        let terms = parse_keyterms(&tanti);

        assert!(terms.len() <= MAX_KEYTERMS);
        assert!(terms.iter().map(|t| t.chars().count()).sum::<usize>() <= MAX_KEYTERMS_TOTAL_CHARS);
        assert_eq!(terms.len(), 90, "novanta termini da undici caratteri stanno nei mille");
    }
}
