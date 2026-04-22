import { invoke } from "@tauri-apps/api/core";

export async function logDebug(message) {
  try {
    await invoke("append_debug_log", { message });
  } catch {
    // Ignore logging failures during debugging.
  }
}
