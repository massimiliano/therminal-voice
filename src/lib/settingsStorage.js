import { load } from "@tauri-apps/plugin-store";

let settingsStorePromise;

export async function getSettingsStore() {
  if (!settingsStorePromise) {
    settingsStorePromise = load("settings.json", { autoSave: false });
  }

  return settingsStorePromise;
}

export async function readSetting(key) {
  const store = await getSettingsStore();
  return store.get(key);
}

export async function deleteSetting(key) {
  const store = await getSettingsStore();

  await store.delete(key);
  await store.save();
}

export async function persistSettingsPatch(patch) {
  const store = await getSettingsStore();

  await Promise.all(
    Object.entries(patch).map(([key, value]) => store.set(key, value)),
  );

  await store.save();
}
