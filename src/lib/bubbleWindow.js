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
  BUBBLE_WINDOW_LABEL,
  DEFAULT_BUBBLE_STATE,
  getBubbleWindowSize,
  isBubbleBusyPhase,
  normalizeBubblePosition,
} from "./bubble";
import { logDebug } from "./debugLog";
import { IS_MAC } from "./platform";
import { deleteSetting, readSetting } from "./settingsStorage";

let bubbleWindowPromise;
/// Ultima fase per cui la visibilita e stata aggiornata.
///
/// Tenere memoria della *fase* e non della visibilita e voluto: durante la dettatura
/// publishBubbleState viene chiamata decine di volte al secondo per il livello audio,
/// e non ha senso riordinare la finestra ogni volta. Ricordare invece se la pill sia
/// gia visibile porta a un guasto silenzioso, perche basta un errore a meta ciclo
/// perche quel valore resti disallineato dalla realta e la pill non compaia mai piu.
let lastPublishedPhase = null;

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
  const phase = nextState?.phase ?? "idle";
  const shouldBeVisible = isBubbleBusyPhase(phase);

  if (phase !== lastPublishedPhase) {
    lastPublishedPhase = phase;

    try {
      if (IS_MAC) {
        // show() di Tauri rende la finestra visibile per l'applicazione ma non la
        // ordina nello stack del window server: risultato, una pill che esiste,
        // cambia stato e non si vede. Il percorso nativo la ordina davvero.
        await invoke("set_bubble_visible", { visible: shouldBeVisible });
      } else if (shouldBeVisible) {
        await bubbleWindow.show();
      } else {
        await bubbleWindow.hide();
      }
    } catch (error) {
      // Il prossimo cambio di fase riprovera: non resta uno stato bloccato.
      lastPublishedPhase = null;
      logDebug(
        `Pill ${shouldBeVisible ? "show" : "hide"} fallito: ${error?.message || String(error)}`,
      );
    }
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
