import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { LogicalSize } from "@tauri-apps/api/window";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  BUBBLE_POSITION_KEY,
  BUBBLE_STATE_EVENT,
  DEFAULT_BUBBLE_STATE,
  getBubbleWindowSize,
} from "../lib/bubble";
import { buildBubblePosition } from "../lib/bubbleWindow";
import { logDebug } from "../lib/debugLog";
import { persistSettingsPatch } from "../lib/settingsStorage";

const bubbleWindow = getCurrentWebviewWindow();
const APP_NAME = "Therminal Voice";

const PHASE_STYLES = {
  idle: {
    core: "rgba(98, 216, 200, 0.98)",
    halo: "rgba(98, 216, 200, 0.44)",
    ring: "rgba(98, 216, 200, 0.58)",
    border: "rgba(98, 216, 200, 0.18)",
  },
  transcribing: {
    core: "rgba(216, 154, 86, 0.98)",
    halo: "rgba(216, 154, 86, 0.48)",
    ring: "rgba(239, 191, 120, 0.7)",
    border: "rgba(216, 154, 86, 0.24)",
  },
  rewriting: {
    core: "rgba(98, 216, 200, 0.98)",
    halo: "rgba(98, 216, 200, 0.48)",
    ring: "rgba(142, 240, 220, 0.7)",
    border: "rgba(98, 216, 200, 0.24)",
  },
  pasting: {
    core: "rgba(102, 221, 184, 0.98)",
    halo: "rgba(102, 221, 184, 0.48)",
    ring: "rgba(102, 221, 184, 0.7)",
    border: "rgba(102, 221, 184, 0.24)",
  },
  error: {
    core: "rgba(239, 191, 120, 0.98)",
    halo: "rgba(239, 191, 120, 0.52)",
    ring: "rgba(239, 191, 120, 0.76)",
    border: "rgba(239, 191, 120, 0.3)",
  },
};

function BubbleWaveform({ level }) {
  const heights = [0.34, 0.56, 0.82, 1, 0.76, 0.5].map((factor) => {
    const base = 4;
    const amplitude = Math.min(level * 44, 13);
    return Math.round(base + amplitude * factor);
  });

  return (
    <div className="flex h-6 items-center justify-center gap-[3px]" aria-hidden="true">
      {heights.map((height, index) => (
        <span
          key={index}
          className="w-[3px] rounded-full bg-[linear-gradient(180deg,rgba(216,154,86,0.95),rgba(98,216,200,0.9))] animate-wave"
          style={{
            height: `${height}px`,
            opacity: 0.55 + index * 0.06,
            animationDelay: `${index * 80}ms`,
          }}
        />
      ))}
    </div>
  );
}

function TranscribingMotion() {
  return (
    <div className="flex h-6 items-center justify-center" aria-hidden="true">
      <span
        className="h-4 w-4 rounded-full border-2 border-vp-border/70 border-t-vp-gold-soft animate-spin"
      />
    </div>
  );
}

function BubbleContent({ phase, audioLevel }) {
  if (phase === "recording" || phase === "starting") {
    return (
      <div className="flex w-full items-center justify-center" data-tauri-drag-region>
        <BubbleWaveform level={phase === "recording" ? audioLevel : 0.1} />
      </div>
    );
  }

  if (phase === "transcribing") {
    return (
      <div className="flex w-full items-center justify-center" data-tauri-drag-region>
        <TranscribingMotion />
      </div>
    );
  }

  return (
    <span className="w-full truncate text-center text-[10px] font-semibold uppercase tracking-[0.14em] text-vp-text/90" data-tauri-drag-region>
      {APP_NAME}
    </span>
  );
}

function AppBubble({ phase, audioLevel }) {
  const appearance = PHASE_STYLES[phase] || PHASE_STYLES.idle;

  return (
    <div
      className="relative flex h-full w-full items-center justify-between overflow-hidden rounded-[18px] border bg-vp-bg/85 px-3 py-2 backdrop-blur-md animate-fade-in-scale"
      style={{
        borderColor: appearance.border,
      }}
      data-tauri-drag-region
    >
      <BubbleContent phase={phase} audioLevel={audioLevel} />
    </div>
  );
}

function RecorderBubble() {
  const [bubbleState, setBubbleState] = useState(DEFAULT_BUBBLE_STATE);
  const savePositionTimerRef = useRef(null);
  const phase = bubbleState.phase || "idle";
  const size = useMemo(() => getBubbleWindowSize(phase), [phase]);

  const applyBubbleState = (payload) => {
    setBubbleState((current) => ({
      ...current,
      ...payload,
      phase: typeof payload?.phase === "string" ? payload.phase : current.phase,
      audioLevel:
        typeof payload?.audioLevel === "number"
          ? Math.max(0, Math.min(1, payload.audioLevel))
          : current.audioLevel,
      recordingMs:
        typeof payload?.recordingMs === "number"
          ? Math.max(0, Math.round(payload.recordingMs))
          : current.recordingMs,
    }));
  };

  useEffect(() => {
    document.body.style.overflow = "hidden";
    document.body.style.userSelect = "none";
    document.body.style.background = "transparent";
    document.body.style.backgroundImage = "none";
    document.documentElement.style.overflow = "hidden";
    document.documentElement.style.background = "transparent";
    document.documentElement.style.backgroundImage = "none";
    logDebug("Bubble mounted");

    return () => {
      logDebug("Bubble unmounted");
      document.body.style.overflow = "";
      document.body.style.userSelect = "";
      document.body.style.background = "";
      document.body.style.backgroundImage = "";
      document.documentElement.style.overflow = "";
      document.documentElement.style.background = "";
      document.documentElement.style.backgroundImage = "";
    };
  }, []);

  useEffect(() => {
    logDebug(`Bubble phase=${phase}`);
  }, [phase]);

  useEffect(() => {
    let disposed = false;
    const cleanupFns = [];

    const addCleanup = (cleanup) => {
      if (!cleanup) {
        return;
      }

      if (disposed) {
        cleanup();
        return;
      }

      cleanupFns.push(cleanup);
    };

    const bindWindowEvents = async () => {
      const initialState = await invoke("get_bubble_state");

      if (disposed) {
        return;
      }

      applyBubbleState(initialState);
      logDebug(`Bubble initial phase=${initialState?.phase || "idle"}`);

      const unlistenState = await bubbleWindow.listen(BUBBLE_STATE_EVENT, (event) => {
        if (disposed) {
          return;
        }

        applyBubbleState(event.payload);
      });
      addCleanup(unlistenState);

      const unlistenMoved = await bubbleWindow.onMoved(({ payload }) => {
        if (disposed) {
          return;
        }

        const nextPosition = buildBubblePosition(payload.x, payload.y);

        if (!nextPosition) {
          return;
        }

        window.clearTimeout(savePositionTimerRef.current);
        savePositionTimerRef.current = window.setTimeout(() => {
          persistSettingsPatch({
            [BUBBLE_POSITION_KEY]: nextPosition,
          }).catch(() => null);
        }, 120);
      });
      addCleanup(unlistenMoved);

      const unlistenClose = await bubbleWindow.onCloseRequested((event) => {
        event.preventDefault();
      });
      addCleanup(unlistenClose);
    };

    bindWindowEvents().catch((error) => {
      logDebug(`Bubble window event binding failed: ${error?.message || String(error)}`);
    });

    return () => {
      disposed = true;
      cleanupFns.forEach((cleanup) => cleanup());
      window.clearTimeout(savePositionTimerRef.current);
    };
  }, []);

  useEffect(() => {
    bubbleWindow
      .setSize(new LogicalSize(size.width, size.height))
      .catch((error) => {
        logDebug(`Bubble window resize failed: ${error?.message || String(error)}`);
      });
  }, [size.height, size.width]);

  const handleMouseDown = (event) => {
    if (event.button !== 0) {
      return;
    }

    bubbleWindow.startDragging().catch(() => null);
  };

  return (
    <div className="flex h-screen w-screen items-center justify-center bg-transparent">
      <div
        role="presentation"
        onMouseDown={handleMouseDown}
        className="relative h-full w-full"
        data-tauri-drag-region
      >
        <AppBubble phase={phase} audioLevel={bubbleState.audioLevel} />
      </div>
    </div>
  );
}

export default RecorderBubble;
