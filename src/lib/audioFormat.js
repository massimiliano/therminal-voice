import { logDebug } from "./debugLog";

// WebKit e Chromium non registrano negli stessi formati: dare per scontato webm
// significa far fallire la registrazione dove webm non c'e. L'ordine va dal formato
// piu compatto per il parlato al piu universale, e tutti sono accettati da Whisper.
const CANDIDATE_MIME_TYPES = [
  "audio/webm;codecs=opus",
  "audio/webm",
  "audio/mp4;codecs=opus",
  "audio/mp4",
  "audio/ogg;codecs=opus",
];

const MIME_EXTENSIONS = {
  "audio/webm": "webm",
  "audio/mp4": "m4a",
  "audio/ogg": "ogg",
  "audio/mpeg": "mp3",
  "audio/wav": "wav",
};

export function resolveRecordingMimeType() {
  const supported = CANDIDATE_MIME_TYPES.find((type) =>
    window.MediaRecorder?.isTypeSupported?.(type),
  );

  if (!supported) {
    // Nessun candidato riconosciuto: si lascia scegliere al browser invece di
    // imporre un formato che farebbe fallire il costruttore.
    logDebug("Nessun formato audio candidato supportato, uso il predefinito del sistema");
    return "";
  }

  return supported;
}

/// Groq riconosce il formato dall'estensione del file caricato: sbagliarla fa
/// rifiutare un audio perfettamente valido.
export function fileNameForMimeType(mimeType) {
  const base = (mimeType || "").split(";")[0].trim();
  return `recording.${MIME_EXTENSIONS[base] || "webm"}`;
}
