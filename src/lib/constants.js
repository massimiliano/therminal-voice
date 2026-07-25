import { IS_MAC } from "./platform";

export const DEFAULT_SHORTCUT = IS_MAC ? "Fn" : "Ctrl+Shift+R";

export const WHISPER_MODELS = [
  { id: "whisper-large-v3-turbo" },
  { id: "whisper-large-v3" },
];

// I modelli di riscrittura sono tutti a reasoning: senza un tetto esplicito al ragionamento
// bruciano centinaia di token per correggere due virgole, e qwen restituisce il proprio
// monologo interno al posto del testo. reasoningEffort tiene la riscrittura sotto il mezzo secondo.
export const REWRITE_MODELS = [
  { id: "qwen/qwen3.6-27b", reasoningEffort: "none" },
  { id: "openai/gpt-oss-120b", reasoningEffort: "low" },
  { id: "openai/gpt-oss-20b", reasoningEffort: "low" },
];

// Groq ha spento mixtral-8x7b-32768 il 20 marzo 2025 e spegne i due Llama il 16 agosto 2026.
const RETIRED_REWRITE_MODELS = {
  "mixtral-8x7b-32768": "qwen/qwen3.6-27b",
  "llama-3.1-8b-instant": "qwen/qwen3.6-27b",
  "llama-3.3-70b-versatile": "qwen/qwen3.6-27b",
};

export function getRewriteModelOptions(modelId) {
  return REWRITE_MODELS.find((model) => model.id === modelId) ?? {};
}

export function migrateRewriteModel(modelId) {
  if (typeof modelId !== "string" || !modelId.trim()) {
    return DEFAULTS.rewriteModel;
  }

  return RETIRED_REWRITE_MODELS[modelId] ?? modelId;
}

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
  rewriteModel: "qwen/qwen3.6-27b",
  language: "it",
  uiLanguage: "it",
  audioInputDeviceId: "",
  rewriteEnabled: true,
  rewritePrompt: getDefaultRewritePrompt("it"),
  // Su Mac il gesto e fn tenuto premuto, intercettato dall'event tap.
  // Altrove fn non e disponibile e si resta sulla combinazione classica.
  startShortcut: DEFAULT_SHORTCUT,
  stopShortcut: DEFAULT_SHORTCUT,
  settingsSections: DEFAULT_SETTINGS_SECTIONS,
};
