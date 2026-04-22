import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";

const DEFAULT_STATS = {
  sessions: 0,
  totalRecordingMs: 0,
  totalWords: 0,
  totalRewriteMs: 0,
  totalTranscriptionMs: 0,
  resetAt: 0,
};

let statsLoadPromise;

async function loadStats() {
  const stats = await invoke("get_usage_stats");
  return {
    ...DEFAULT_STATS,
    ...stats,
    hydrated: true,
  };
}

function calculateAverageSpeed(state) {
  if (!state.totalRecordingMs || !state.totalWords) {
    return 0;
  }

  return Math.round((state.totalWords / state.totalRecordingMs) * 60000);
}

function calculateEstimatedTimeSaved(state) {
  if (!state.totalWords) {
    return 0;
  }

  const typingMs = (state.totalWords / 40) * 60000;
  const actualMs = state.totalRecordingMs + state.totalRewriteMs + state.totalTranscriptionMs;
  return Math.max(0, Math.round(typingMs - actualMs));
}

function calculateEfficiency(state) {
  if (!state.totalWords) {
    return 0;
  }

  const typingMs = (state.totalWords / 40) * 60000;
  const actualMs = state.totalRecordingMs + state.totalRewriteMs + state.totalTranscriptionMs;

  if (!typingMs || !actualMs) {
    return 0;
  }

  return Math.max(0, Math.round((calculateEstimatedTimeSaved(state) / typingMs) * 100));
}

export const useStatsStore = create((set, get) => ({
  ...DEFAULT_STATS,
  hydrated: false,
  initialize: async () => {
    if (get().hydrated) {
      return;
    }

    if (!statsLoadPromise) {
      statsLoadPromise = loadStats().finally(() => {
        statsLoadPromise = undefined;
      });
    }

    set(await statsLoadPromise);
  },
  reload: async () => {
    if (!statsLoadPromise) {
      statsLoadPromise = loadStats().finally(() => {
        statsLoadPromise = undefined;
      });
    }

    set(await statsLoadPromise);
  },
  averageSpeed: () => calculateAverageSpeed(get()),
  estimatedTimeSaved: () => calculateEstimatedTimeSaved(get()),
  efficiency: () => calculateEfficiency(get()),
  addSession: async () => undefined,
  resetStats: async () => {
    await invoke("reset_usage_stats");
    await get().reload();
  },
}));
