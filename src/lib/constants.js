export const WHISPER_MODELS = [
  { id: "whisper-large-v3-turbo" },
  { id: "whisper-large-v3" },
];

export const REWRITE_MODELS = [
  { id: "llama-3.3-70b-versatile" },
  { id: "llama-3.1-8b-instant" },
  { id: "mixtral-8x7b-32768" },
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

export const REWRITE_PROMPT_PLACEHOLDER = "[[text]]";

const LEGACY_DEFAULT_REWRITE_PROMPTS = {
  en: "Correct spelling, punctuation, and grammar in the following audio transcription. Preserve the original meaning. Reply ONLY with the corrected text, nothing else.",
  it: "Correggi ortografia, punteggiatura e grammatica del seguente testo trascritto da audio. Mantieni il significato originale. Rispondi SOLO con il testo corretto, nient'altro.",
};

export const DEFAULT_SETTINGS_SECTIONS = {
  live: true,
  api: true,
  interface: true,
  audio: true,
  rewrite: true,
  shortcut: true,
  analytics: false,
  history: false,
  metrics: false,
};

export function getDefaultRewritePrompt(uiLanguage = "it") {
  if (uiLanguage === "en") {
    return [
      "Rewrite only the content wrapped in the XML tag below.",
      "Preserve the original meaning unless this template explicitly asks for translation or style changes.",
      "Return only the final rewritten text, with no explanations, no bullet points, and no XML tags.",
      "",
      "Correct spelling, punctuation, and grammar:",
      "<rewrite_input>",
      REWRITE_PROMPT_PLACEHOLDER,
      "</rewrite_input>",
    ].join("\n");
  }

  return [
    "Riscrivi solo il contenuto racchiuso nel tag XML qui sotto.",
    "Mantieni il significato originale, a meno che questo template non chieda esplicitamente traduzione o cambi di stile.",
    "Rispondi solo con il testo finale riscritto, senza spiegazioni, senza elenco puntato e senza tag XML.",
    "",
    "Correggi ortografia, punteggiatura e grammatica:",
    "<rewrite_input>",
    REWRITE_PROMPT_PLACEHOLDER,
    "</rewrite_input>",
  ].join("\n");
}

export function migrateRewritePromptTemplate(prompt, uiLanguage = "it") {
  if (typeof prompt !== "string" || !prompt.trim()) {
    return getDefaultRewritePrompt(uiLanguage);
  }

  const normalizedPrompt = prompt.trim();

  if (Object.values(LEGACY_DEFAULT_REWRITE_PROMPTS).includes(normalizedPrompt)) {
    return getDefaultRewritePrompt(uiLanguage);
  }

  return prompt;
}

export const DEFAULTS = {
  apiKey: "",
  whisperModel: "whisper-large-v3-turbo",
  rewriteModel: "llama-3.3-70b-versatile",
  language: "it",
  uiLanguage: "it",
  audioInputDeviceId: "",
  rewriteEnabled: true,
  rewritePrompt: getDefaultRewritePrompt("it"),
  startShortcut: "Ctrl+Shift+R",
  stopShortcut: "Ctrl+Shift+R",
  settingsSections: DEFAULT_SETTINGS_SECTIONS,
};
