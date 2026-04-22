import { invoke } from "@tauri-apps/api/core";

export async function listHistoryEntries() {
  return invoke("list_history_entries");
}

export async function copyHistoryText(text) {
  return invoke("copy_text_to_clipboard", { text });
}

export async function updateHistoryFavorite(id, favorite) {
  return invoke("update_history_favorite", {
    payload: { id, favorite },
  });
}

export async function deleteHistoryEntry(id) {
  return invoke("delete_history_entry", { id });
}

export async function clearHistoryEntries() {
  return invoke("clear_history_entries");
}
