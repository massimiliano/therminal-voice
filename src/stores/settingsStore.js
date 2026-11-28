import { create } from "zustand";
import { emit } from "@tauri-apps/api/event";
import {
  DEFAULTS,
  DEFAULT_SETTINGS_SECTIONS,
} from "../lib/constants";
import { getSettingsStore, persistSettingsPatch } from "../lib/settingsStorage";

async function persistSettings(state) {
  await persistSettingsPatch({
    // Il motore si salva solo dopo una scelta esplicita. Salvare quello dedotto
    // lo renderebbe una scelta, e chi ha solo Groq resterebbe su Groq anche
    // dopo aver inserito una chiave ElevenLabs.
    ...(state.engine ? { engine: state.engine } : {}),
    elevenLabsApiKey: state.elevenLabsApiKey,
    keyterms: state.keyterms,
    cleanFillers: state.cleanFillers,
    apiKey: state.apiKey,
    whisperModel: state.whisperModel,
    language: state.language,
    uiLanguage: state.uiLanguage,
    audioInputDeviceId: state.audioInputDeviceId,
    startShortcut: state.startShortcut,
    stopShortcut: state.stopShortcut,
    settingsSections: state.settingsSections,
  });
}

async function emitShortcutsChanged(state) {
  await emit("shortcuts-changed", {
    startShortcut: state.startShortcut,
    stopShortcut: state.stopShortcut,
  });
}

function buildSetter(key, afterPersist) {
  return async (value) => {
    useSettingsStore.setState({ [key]: value });
    const nextState = useSettingsStore.getState();
    await persistSettings(nextState);

    if (afterPersist) {
      await afterPersist(value, nextState);
    }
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
    const legacyShortcut = await store.get("shortcut");
    const rawState = Object.fromEntries(entries);

    const nextState = Object.fromEntries(
      entries.map(([key, value]) => [key, value ?? DEFAULTS[key]]),
    );
    const migratedStartShortcut =
      typeof rawState.startShortcut === "string"
        ? rawState.startShortcut
        : typeof legacyShortcut === "string"
          ? legacyShortcut
          : DEFAULTS.startShortcut;
    const migratedStopShortcut =
      typeof rawState.stopShortcut === "string"
        ? rawState.stopShortcut
        : typeof legacyShortcut === "string"
          ? legacyShortcut
          : migratedStartShortcut;

    set({
      ...nextState,
      startShortcut: migratedStartShortcut,
      stopShortcut: migratedStopShortcut,
      settingsSections: {
        ...DEFAULT_SETTINGS_SECTIONS,
        ...(nextState.settingsSections ?? {}),
      },
      hydrated: true,
    });

    if (
      migratedStartShortcut !== rawState.startShortcut ||
      migratedStopShortcut !== rawState.stopShortcut
    ) {
      await persistSettings(useSettingsStore.getState());
    }
  },
  setEngine: buildSetter("engine"),
  setElevenLabsApiKey: buildSetter("elevenLabsApiKey"),
  setKeyterms: buildSetter("keyterms"),
  setCleanFillers: buildSetter("cleanFillers"),
  setApiKey: buildSetter("apiKey"),
  setWhisperModel: buildSetter("whisperModel"),
  setLanguage: buildSetter("language"),
  setUiLanguage: buildSetter("uiLanguage"),
  setAudioInputDeviceId: buildSetter("audioInputDeviceId"),
  setStartShortcut: buildSetter("startShortcut", async (_startShortcut, nextState) => {
    await emitShortcutsChanged(nextState);
  }),
  setStopShortcut: buildSetter("stopShortcut", async (_stopShortcut, nextState) => {
    await emitShortcutsChanged(nextState);
  }),
  toggleSettingsSection: async (section) => {
    const nextSections = {
      ...DEFAULT_SETTINGS_SECTIONS,
      ...(get().settingsSections ?? {}),
      [section]: !(get().settingsSections?.[section] ?? DEFAULT_SETTINGS_SECTIONS[section]),
    };

    set({ settingsSections: nextSections });
    await persistSettings(get());
  },
}));
