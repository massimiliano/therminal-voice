// Chi trascrive. ElevenLabs Scribe lavora in tempo reale, mentre si parla; Groq
// Whisper riceve tutto al rilascio ed era l'unico motore fino alla 0.1.13.
export const ENGINES = [
  { id: "elevenlabs" },
  { id: "groq" },
];

// Stessa regola di resolve_engine in src-tauri/src/config.rs, e deve restare la
// stessa: la finestra mostra il motore che il lato nativo usera davvero. Chi non
// ha mai scelto e ha solo una chiave Groq resta su Groq; appena c'e una chiave
// ElevenLabs si passa al tempo reale.
export function resolveEngine({ engine, elevenLabsApiKey, apiKey }) {
  if (engine === "elevenlabs" || engine === "groq") {
    return engine;
  }

  if ((elevenLabsApiKey ?? "").trim()) {
    return "elevenlabs";
  }

  return (apiKey ?? "").trim() ? "groq" : "elevenlabs";
}

export const WHISPER_MODELS = [
  { id: "whisper-large-v3-turbo" },
  { id: "whisper-large-v3" },
];



export const TRANSCRIPTION_LANGUAGES = [
  { code: "it" },
  { code: "en" },
  { code: "es" },
  { code: "fr" },
  { code: "de" },
  { code: "pt" },
  { code: "auto" },
];

export const UI_LANGUAGES = [
  { code: "it" },
  { code: "en" },
];

export const DEFAULTS = {
  // Vuoto significa "mai scelto": decide resolveEngine dalle chiavi presenti.
  engine: "",
  elevenLabsApiKey: "",
  // Nomi propri e termini tecnici che il modello deve riconoscere, uno per riga.
  keyterms: "",
  // Toglie "ehm" e simili. Non riscrive: le parole dette restano quelle.
  cleanFillers: true,
  // Mostra nella pill le ultime parole riconosciute mentre si parla.
  liveText: true,
  apiKey: "",
  whisperModel: "whisper-large-v3-turbo",
  language: "it",
  uiLanguage: "it",
};
