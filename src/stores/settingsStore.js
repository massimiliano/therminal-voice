import { create } from "zustand";
import { emit } from "@tauri-apps/api/event";
import {
  DEFAULTS,
  DEFAULT_SETTINGS_SECTIONS,
  getDefaultRewritePrompt,
  migrateRewriteModel,
  migrateRewritePromptTemplate,
} from "../lib/constants";
import { getSettingsStore, persistSettingsPatch } from "../lib/settingsStorage";

async function persistSettings(state) {
  await persistSettingsPatch({
    apiKey: state.apiKey,
    whisperModel: state.whisperModel,
    rewriteModel: state.rewriteModel,
    language: state.language,
    uiLanguage: state.uiLanguage,
    audioInputDeviceId: state.audioInputDeviceId,
    rewriteEnabled: state.rewriteEnabled,
    rewritePrompt: state.rewritePrompt,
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
    const migratedRewritePrompt = migrateRewritePromptTemplate(
      nextState.rewritePrompt,
      nextState.uiLanguage,
    );
    const migratedRewriteModel = migrateRewriteModel(nextState.rewriteModel);

    set({
      ...nextState,
      rewritePrompt: migratedRewritePrompt,
      rewriteModel: migratedRewriteModel,
      startShortcut: migratedStartShortcut,
      stopShortcut: migratedStopShortcut,
      settingsSections: {
        ...DEFAULT_SETTINGS_SECTIONS,
        ...(nextState.settingsSections ?? {}),
      },
      hydrated: true,
    });

    if (
      migratedRewritePrompt !== nextState.rewritePrompt ||
      migratedRewriteModel !== nextState.rewriteModel
    ) {
      await persistSettings(useSettingsStore.getState());
    }
  },
  setApiKey: buildSetter("apiKey"),
  setWhisperModel: buildSetter("whisperModel"),
  setRewriteModel: buildSetter("rewriteModel"),
  setLanguage: buildSetter("language"),
  setUiLanguage: buildSetter("uiLanguage"),
  setAudioInputDeviceId: buildSetter("audioInputDeviceId"),
  setRewriteEnabled: buildSetter("rewriteEnabled"),
  setRewritePrompt: buildSetter("rewritePrompt"),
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
  resetRewritePrompt: async () => {
    set({ rewritePrompt: getDefaultRewritePrompt(get().uiLanguage) });
    await persistSettings(get());
  },
}));
