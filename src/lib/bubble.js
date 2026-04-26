export const BUBBLE_WINDOW_LABEL = "bubble";
export const BUBBLE_STATE_EVENT = "bubble-state-changed";
export const BUBBLE_POSITION_KEY = "bubblePosition";

export const DEFAULT_BUBBLE_STATE = Object.freeze({
  phase: "idle",
  audioLevel: 0,
  recordingMs: 0,
});

export const BUBBLE_WINDOW_SIZES = Object.freeze({
  compact: { width: 168, height: 42 },
  expanded: { width: 168, height: 42 },
});

const EXPANDED_PHASES = new Set(["starting", "recording"]);
const BUSY_PHASES = new Set(["transcribing", "rewriting", "pasting", "error"]);

export function isBubbleExpandedPhase(phase) {
  return EXPANDED_PHASES.has(phase);
}

export function isBubbleBusyPhase(phase) {
  return EXPANDED_PHASES.has(phase) || BUSY_PHASES.has(phase);
}

export function getBubbleWindowSize(phase) {
  return isBubbleExpandedPhase(phase)
    ? BUBBLE_WINDOW_SIZES.expanded
    : BUBBLE_WINDOW_SIZES.compact;
}

export function normalizeBubblePosition(position) {
  if (
    !position ||
    typeof position.x !== "number" ||
    typeof position.y !== "number" ||
    Number.isNaN(position.x) ||
    Number.isNaN(position.y)
  ) {
    return null;
  }

  return {
    x: Math.round(position.x),
    y: Math.round(position.y),
  };
}
