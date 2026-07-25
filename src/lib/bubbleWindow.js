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

const BUBBLE_BOTTOM_MARGIN = 18;

async function resolveDefaultBubblePosition() {
  const monitor = (await currentMonitor()) || (await primaryMonitor());
  const compactSize = getBubbleWindowSize("idle");

  if (!monitor) {
    return { x: 24, y: 24 };
  }

  // workArea arriva in pixel fisici, mentre le opzioni x/y della finestra sono in punti
  // logici. Su uno schermo Retina a scala 2 la differenza manda la pill fuori dallo
  // schermo, che e esattamente il modo in cui il problema si presenta: la finestra
  // esiste, cambia stato, e non la vede nessuno.
  const scale = monitor.scaleFactor || 1;
  const areaX = monitor.workArea.position.x / scale;
  const areaY = monitor.workArea.position.y / scale;
  const areaWidth = monitor.workArea.size.width / scale;
  const areaHeight = monitor.workArea.size.height / scale;

  return {
    x: Math.round(areaX + (areaWidth - compactSize.width) / 2),
    y: Math.round(areaY + areaHeight - compactSize.height - BUBBLE_BOTTOM_MARGIN),
  };
}

/// Scarta una posizione salvata che cadrebbe fuori dallo schermo: succede cambiando
/// monitor, e succedeva con le posizioni scritte prima della correzione sulla scala.
/// Una pill invisibile e indistinguibile da un'app rotta.
async function resolveVisiblePosition(position) {
  if (!position) {
    return null;
  }

  const monitor = (await currentMonitor()) || (await primaryMonitor());

  if (!monitor) {
    return position;
  }

  const scale = monitor.scaleFactor || 1;
  const size = getBubbleWindowSize("idle");
  const areaX = monitor.workArea.position.x / scale;
  const areaY = monitor.workArea.position.y / scale;
  const areaWidth = monitor.workArea.size.width / scale;
  const areaHeight = monitor.workArea.size.height / scale;

  // Ne basta un angolo dentro l'area utile perche resti afferrabile con il mouse.
  const isVisible =
    position.x + size.width > areaX &&
    position.x < areaX + areaWidth &&
    position.y + size.height > areaY &&
    position.y < areaY + areaHeight;

  return isVisible ? position : null;
}

async function createBubbleWindow() {
  const existing = await WebviewWindow.getByLabel(BUBBLE_WINDOW_LABEL);

  if (existing) {
    return existing;
  }

  const storedPosition = await resolveVisiblePosition(
    normalizeBubblePosition(await readSetting(BUBBLE_POSITION_KEY)),
  );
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
      // Nasce invisibile: la prima apparizione deve coincidere con l'inizio della
      // dettatura, non con l'avvio dell'app.
      visible: false,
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
  const bubbleWindow = await ensureBubbleWindow();

  // A riposo la pill non deve esserci. Tenerla sempre a schermo la rende un ingombro
  // che si impara a ignorare, e quando poi serve davvero non la si nota piu.
  const shouldBeVisible = isBubbleBusyPhase(nextState?.phase);

  if (shouldBeVisible) {
    await bubbleWindow.show().catch(() => null);
  } else {
    await bubbleWindow.hide().catch(() => null);
  }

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
      message: typeof nextState?.message === "string" ? nextState.message : "",
    },
  });
}

export function buildBubblePosition(x, y) {
  return normalizeBubblePosition({ x, y });
}
