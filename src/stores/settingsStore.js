import { create } from "zustand";
import { DEFAULTS } from "../lib/constants";
import { getSettingsStore, persistSettingsPatch } from "../lib/settingsStorage";

// Qui stanno solo le impostazioni che il lato nativo legge davvero, piu la
// lingua dell'interfaccia. Prima c'erano anche scorciatoie, gesti alternativi e
// microfono: si salvavano, e nessuno li leggeva.

async function persistSettings(state) {
  await persistSettingsPatch({
    // Il motore si salva solo dopo una scelta esplicita. Salvare quello dedotto
    // lo renderebbe una scelta, e chi ha solo Groq resterebbe su Groq anche
    // dopo aver inserito una chiave ElevenLabs.
    ...(state.engine ? { engine: state.engine } : {}),
    elevenLabsApiKey: state.elevenLabsApiKey,
    keyterms: state.keyterms,
    cleanFillers: state.cleanFillers,
    liveText: state.liveText,
    apiKey: state.apiKey,
    whisperModel: state.whisperModel,
    language: state.language,
    uiLanguage: state.uiLanguage,
  });
}

function buildSetter(key) {
  return async (value) => {
    useSettingsStore.setState({ [key]: value });
    await persistSettings(useSettingsStore.getState());
  };
}

export const useSettingsStore = create((set, get) => ({
  ...DEFAULTS,
  hydrated: false,
  initialize: async () => {
    if (get().hydrated) {
      return;
    }

    const store = await getSettingsStore();
    const entries = await Promise.all(
      Object.keys(DEFAULTS).map(async (key) => [key, await store.get(key)]),
    );

    set({
      ...Object.fromEntries(entries.map(([key, value]) => [key, value ?? DEFAULTS[key]])),
      hydrated: true,
    });
  },
  setEngine: buildSetter("engine"),
  setElevenLabsApiKey: buildSetter("elevenLabsApiKey"),
  setKeyterms: buildSetter("keyterms"),
  setCleanFillers: buildSetter("cleanFillers"),
  setLiveText: buildSetter("liveText"),
  setApiKey: buildSetter("apiKey"),
  setWhisperModel: buildSetter("whisperModel"),
  setLanguage: buildSetter("language"),
  setUiLanguage: buildSetter("uiLanguage"),
}));
