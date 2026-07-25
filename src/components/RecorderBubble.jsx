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
import { IS_MAC } from "../lib/platform";
import { persistSettingsPatch } from "../lib/settingsStorage";

const bubbleWindow = getCurrentWebviewWindow();

/// Il colore racconta il passaggio di stato: caldo mentre parli, freddo quando la
/// voce e diventata testo. Non e decorazione, e l'unico feedback che l'utente riceve.
const PHASE_APPEARANCE = {
  idle: { bar: "rgba(236, 239, 234, 0.55)", glow: "transparent" },
  starting: { bar: "rgba(224, 138, 60, 0.75)", glow: "rgba(224, 138, 60, 0.25)" },
  recording: { bar: "rgba(224, 138, 60, 0.98)", glow: "rgba(224, 138, 60, 0.38)" },
  transcribing: { bar: "rgba(180, 160, 140, 0.95)", glow: "rgba(180, 160, 140, 0.28)" },
  rewriting: { bar: "rgba(127, 166, 160, 0.95)", glow: "rgba(127, 166, 160, 0.28)" },
  pasting: { bar: "rgba(127, 166, 160, 0.98)", glow: "rgba(127, 166, 160, 0.34)" },
  error: { bar: "rgba(224, 138, 60, 0.95)", glow: "rgba(224, 138, 60, 0.3)" },
};

const BAR_COUNT = 5;
/// Profilo di ampiezza: le barre centrali reagiscono di piu, come una vera forma d'onda.
const BAR_WEIGHTS = [0.42, 0.78, 1, 0.78, 0.42];

function Waveform({ level, phase }) {
  const appearance = PHASE_APPEARANCE[phase] || PHASE_APPEARANCE.idle;
  const isLive = phase === "recording";

  const heights = useMemo(() => {
    if (!isLive) {
      return BAR_WEIGHTS.map((weight) => 3 + weight * 3);
    }

    // Il livello grezzo e piccolo e nervoso: la radice lo apre sui valori bassi,
    // dove sta il parlato normale, senza far saturare le barre appena si alza la voce.
    const amplified = Math.min(1, Math.sqrt(Math.max(0, level)) * 1.9);
    return BAR_WEIGHTS.map((weight) => 3 + amplified * weight * 15);
  }, [isLive, level]);

  return (
    <div className="flex h-full items-center justify-center gap-[3px]" aria-hidden="true">
      {heights.map((height, index) => (
        <span
          key={index}
          className="w-[3px] rounded-full"
          style={{
            height: `${height}px`,
            background: appearance.bar,
            // Solo il colore e l'altezza si animano: sono proprieta che il compositor
            // gestisce senza rilayout, quindi restano fluide anche sotto carico.
            transition: isLive
              ? "height 90ms cubic-bezier(0.22, 1, 0.36, 1), background 220ms ease"
              : "height 220ms cubic-bezier(0.22, 1, 0.36, 1), background 220ms ease",
          }}
        />
      ))}
    </div>
  );
}

function Spinner({ phase }) {
  const appearance = PHASE_APPEARANCE[phase] || PHASE_APPEARANCE.idle;

  return (
    <span
      className="h-[13px] w-[13px] rounded-full border-[1.5px] border-transparent animate-spin-slow"
      style={{ borderTopColor: appearance.bar, borderRightColor: appearance.bar }}
      aria-hidden="true"
    />
  );
}

function PillContent({ phase, audioLevel, message }) {
  if (phase === "error") {
    return (
      <span className="truncate px-1 text-[11px] font-medium leading-none text-vp-text/90">
        {message || "Qualcosa non ha funzionato"}
      </span>
    );
  }

  if (phase === "transcribing" || phase === "rewriting" || phase === "pasting") {
    return <Spinner phase={phase} />;
  }

  return <Waveform level={audioLevel} phase={phase} />;
}

function RecorderBubble() {
  const [bubbleState, setBubbleState] = useState(DEFAULT_BUBBLE_STATE);
  const [entered, setEntered] = useState(false);
  const savePositionTimerRef = useRef(null);
  const phase = bubbleState.phase || "idle";
  const size = useMemo(() => getBubbleWindowSize(phase), [phase]);
  const appearance = PHASE_APPEARANCE[phase] || PHASE_APPEARANCE.idle;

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

    // Sopra ogni finestra e sopra le app a schermo intero: senza questo la pill
    // sparisce proprio quando si detta dentro un'app a tutto schermo.
    if (IS_MAC) {
      invoke("pin_bubble_window").catch((error) => {
        logDebug(`Pin della pill fallito: ${error?.message || String(error)}`);
      });
    }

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

  // L'ingresso parte al primo frame utile dopo il montaggio, cosi la transizione
  // ha uno stato di partenza da cui muoversi.
  useEffect(() => {
    const frame = window.requestAnimationFrame(() => setEntered(true));
    return () => window.cancelAnimationFrame(frame);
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

      // onMoved riporta pixel fisici, mentre la posizione va risalvata in punti logici:
      // sono le stesse unita con cui la finestra viene ricreata al riavvio.
      const scaleFactor = (await bubbleWindow.scaleFactor().catch(() => 1)) || 1;

      const unlistenMoved = await bubbleWindow.onMoved(({ payload }) => {
        if (disposed) {
          return;
        }

        const nextPosition = buildBubblePosition(
          payload.x / scaleFactor,
          payload.y / scaleFactor,
        );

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

  const isRecording = phase === "recording" || phase === "starting";

  return (
    <div className="flex h-screen w-screen items-end justify-center bg-transparent pb-[6px]">
      <div
        role="presentation"
        onMouseDown={handleMouseDown}
        className="flex items-center justify-center rounded-full px-3"
        style={{
          // La pill parte piccola e cresce: l'apertura e il segnale che l'app
          // sta ascoltando, e arriva prima di qualunque testo.
          height: isRecording ? "30px" : "26px",
          minWidth: phase === "error" ? "auto" : isRecording ? "76px" : "56px",
          maxWidth: "100%",
          background: "rgba(11, 14, 17, 0.82)",
          border: "0.5px solid rgba(255, 255, 255, 0.09)",
          boxShadow: `0 6px 20px rgba(0, 0, 0, 0.32), 0 0 18px ${appearance.glow}`,
          backdropFilter: "blur(18px) saturate(140%)",
          WebkitBackdropFilter: "blur(18px) saturate(140%)",
          opacity: entered ? 1 : 0,
          transform: entered ? "translateY(0) scale(1)" : "translateY(6px) scale(0.9)",
          transition:
            "height 260ms cubic-bezier(0.22, 1, 0.36, 1), min-width 260ms cubic-bezier(0.22, 1, 0.36, 1), opacity 180ms ease-out, transform 260ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 260ms ease",
        }}
        data-tauri-drag-region
      >
        <PillContent phase={phase} audioLevel={bubbleState.audioLevel} message={bubbleState.message} />
      </div>
    </div>
  );
}

export default RecorderBubble;
