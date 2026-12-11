import { create } from "zustand";
import { listHistoryEntries } from "../lib/history";

// La cronologia sta in un posto solo. Prima la caricavano tre componenti, ognuno
// per conto suo, e a ogni dettatura la rileggevano tutti e tre.
export const useHistoryStore = create((set, get) => ({
  entries: [],
  hydrated: false,
  error: "",
  /// Le dettature arrivate mentre la finestra era aperta: sono quelle che si
  /// vedono stampare.
  freshIds: new Set(),

  load: async () => {
    try {
      const loaded = await listHistoryEntries();
      const entries = [...loaded].sort((a, b) => b.createdAt - a.createdAt);

      const known = new Set(get().entries.map((entry) => entry.id));
      const freshIds = get().hydrated
        ? new Set(entries.filter((entry) => !known.has(entry.id)).map((entry) => entry.id))
        : new Set();

      set({ entries, hydrated: true, error: "", freshIds });
    } catch (error) {
      set({ hydrated: true, error: error?.message || String(error) });
    }
  },

  patch: (id, changes) => {
    set({
      entries: get().entries.map((entry) => (entry.id === id ? { ...entry, ...changes } : entry)),
    });
  },

  remove: (id) => {
    set({ entries: get().entries.filter((entry) => entry.id !== id) });
  },

  clear: () => {
    set({ entries: [] });
  },
}));
