import { invoke } from "@tauri-apps/api/core";
import {
  currentMonitor,
  LogicalPosition,
  LogicalSize,
  primaryMonitor,
} from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  BUBBLE_POSITION_KEY,
  BUBBLE_STATE_EVENT,
  BUBBLE_WINDOW_LABEL,
  DEFAULT_BUBBLE_STATE,
  getBubbleWindowSize,
  normalizeBubblePosition,
} from "./bubble";
import { deleteSetting, readSetting } from "./settingsStorage";

let bubbleWindowPromise;

async function resolveDefaultBubblePosition() {
  const monitor = (await currentMonitor()) || (await primaryMonitor());
  const compactSize = getBubbleWindowSize("idle");

  if (!monitor) {
    return { x: 24, y: 24 };
  }

  return {
    x: Math.round(
      monitor.workArea.position.x + (monitor.workArea.size.width - compactSize.width) / 2,
    ),
    y: Math.round(monitor.workArea.position.y + monitor.workArea.size.height - compactSize.height - 18),
  };
}

async function createBubbleWindow() {
  const existing = await WebviewWindow.getByLabel(BUBBLE_WINDOW_LABEL);

  if (existing) {
    return existing;
  }

  const storedPosition = normalizeBubblePosition(await readSetting(BUBBLE_POSITION_KEY));
  const initialPosition = storedPosition || (await resolveDefaultBubblePosition());
  const initialSize = getBubbleWindowSize("idle");

  return new Promise((resolve, reject) => {
    const bubbleWindow = new WebviewWindow(BUBBLE_WINDOW_LABEL, {
      url: "/bubble",
      title: "Therminal Voice Bubble",
      x: initialPosition.x,
      y: initialPosition.y,
      width: initialSize.width,
      height: initialSize.height,
      resizable: false,
      minimizable: false,
      maximizable: false,
      closable: false,
      decorations: false,
      transparent: true,
      alwaysOnTop: true,
      skipTaskbar: true,
      shadow: false,
      focus: false,
      visible: true,
      preventOverflow: { width: 16, height: 16 },
    });

    bubbleWindow.once("tauri://created", () => {
      resolve(bubbleWindow);
    });
    bubbleWindow.once("tauri://error", (error) => {
      reject(error);
    });
  });
}

export async function ensureBubbleWindow() {
  if (!bubbleWindowPromise) {
    bubbleWindowPromise = createBubbleWindow().catch((error) => {
      bubbleWindowPromise = undefined;
      throw error;
    });
  }

  return bubbleWindowPromise;
}

export async function resetBubbleWindowPosition() {
  await deleteSetting(BUBBLE_POSITION_KEY);

  const bubbleWindow = await ensureBubbleWindow();
  const position = await resolveDefaultBubblePosition();
  const size = getBubbleWindowSize("idle");

  await bubbleWindow.setSize(new LogicalSize(size.width, size.height));
  await bubbleWindow.setPosition(new LogicalPosition(position.x, position.y));
  await bubbleWindow.show();

  return position;
}

export async function publishBubbleState(nextState) {
  await ensureBubbleWindow();

  await invoke("set_bubble_state", {
    payload: {
      ...DEFAULT_BUBBLE_STATE,
      ...nextState,
      audioLevel:
        typeof nextState?.audioLevel === "number"
          ? Math.max(0, Math.min(1, nextState.audioLevel))
          : DEFAULT_BUBBLE_STATE.audioLevel,
      recordingMs:
        typeof nextState?.recordingMs === "number"
          ? Math.max(0, Math.round(nextState.recordingMs))
          : DEFAULT_BUBBLE_STATE.recordingMs,
    },
  });
}

export function buildBubblePosition(x, y) {
  return normalizeBubblePosition({ x, y });
}
