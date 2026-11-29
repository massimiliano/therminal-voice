//! Perche una trascrizione non e riuscita.
//!
//! Prima era una stringa, e una stringa non dice la cosa che serve sapere:
//! se riprovare ha senso. Una rete caduta per due secondi e una chiave
//! sbagliata finivano nello stesso messaggio, e tutte e due costavano la frase.

#[derive(Debug, Clone)]
pub struct Failure {
    /// Corto, per la pill. Il dettaglio tecnico va nel log.
    pub message: String,
    /// Vero se la stessa richiesta, rifatta fra poco, puo riuscire: rete
    /// assente, tempo scaduto, servizio sovraccarico. Falso per una chiave
    /// rifiutata o una richiesta che il servizio considera sbagliata.
    pub transient: bool,
}

impl Failure {
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: true,
        }
    }

    pub fn permanent(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: false,
        }
    }

    /// Una richiesta che non e nemmeno arrivata a destinazione, o non e tornata.
    pub fn from_request(error: &reqwest::Error) -> Self {
        if error.is_connect() {
            Self::transient("Senza connessione")
        } else if error.is_timeout() {
            Self::transient("Il servizio non ha risposto in tempo")
        } else {
            Self::transient("Trascrizione non riuscita")
        }
    }

    /// Una risposta arrivata, ma con un errore. I 5xx, il 429 e il 408 passano
    /// da soli; gli altri 4xx no, perche dicono che la richiesta e sbagliata.
    pub fn from_status(status: u16, service: &str, detail: Option<String>) -> Self {
        let transient = status >= 500 || status == 429 || status == 408;

        let message = match status {
            401 | 403 => format!("Chiave {service} rifiutata"),
            429 => format!("{service} sta limitando le richieste"),
            _ if transient => format!("{service} non disponibile"),
            _ => match detail {
                Some(detail) if !detail.trim().is_empty() => format!("{service}: {}", detail.trim()),
                _ => format!("{service} ha risposto {status}"),
            },
        };

        Self { message, transient }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_servizio_in_difficolta_si_puo_riprovare() {
        assert!(Failure::from_status(503, "ElevenLabs", None).transient);
        assert!(Failure::from_status(429, "Groq", None).transient);
        assert!(Failure::from_status(408, "Groq", None).transient);
    }

    #[test]
    fn una_chiave_rifiutata_non_passa_riprovando() {
        let failure = Failure::from_status(401, "ElevenLabs", Some("Invalid API key".into()));

        assert!(!failure.transient);
        assert_eq!(failure.message, "Chiave ElevenLabs rifiutata");
    }

    #[test]
    fn il_dettaglio_del_servizio_arriva_quando_spiega_qualcosa() {
        let failure = Failure::from_status(422, "ElevenLabs", Some("audio too short".into()));

        assert!(!failure.transient);
        assert_eq!(failure.message, "ElevenLabs: audio too short");
    }
}
