import { IS_MAC } from "./platform";

export const DEFAULT_SHORTCUT = IS_MAC ? "Fn" : "Ctrl+Shift+R";

export const WHISPER_MODELS = [
  { id: "whisper-large-v3-turbo" },
  { id: "whisper-large-v3" },
];

// I modelli di riscrittura sono tutti a reasoning: senza un tetto esplicito al ragionamento
// bruciano centinaia di token per correggere due virgole, e qwen restituisce il proprio
// monologo interno al posto del testo. reasoningEffort tiene la riscrittura sotto il mezzo secondo.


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

export const DEFAULT_SETTINGS_SECTIONS = {
  live: true,
  api: true,
  interface: true,
  audio: true,
  shortcut: true,
  analytics: false,
  history: false,
  metrics: false,
};

export const DEFAULTS = {
  apiKey: "",
  whisperModel: "whisper-large-v3-turbo",
  language: "it",
  uiLanguage: "it",
  audioInputDeviceId: "",
  // Su Mac il gesto e fn tenuto premuto, intercettato dall'event tap.
  // Altrove fn non e disponibile e si resta sulla combinazione classica.
  startShortcut: DEFAULT_SHORTCUT,
  stopShortcut: DEFAULT_SHORTCUT,
  settingsSections: DEFAULT_SETTINGS_SECTIONS,
};
