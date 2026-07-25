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

/// Il colore racconta il passaggio di stato: caldo mentre parli, freddo quando la
/// voce e diventata testo. E l'unico feedback che arriva all'utente, quindi porta
/// informazione invece di decorare.
const PHASE_TINT = {
  idle: "236, 239, 234",
  starting: "224, 138, 60",
  recording: "224, 138, 60",
  transcribing: "196, 168, 132",
  rewriting: "127, 166, 160",
  pasting: "127, 166, 160",
  error: "224, 138, 60",
};

const BARS = 5;
/// Profilo di ampiezza: le barre centrali reagiscono di piu, come una forma d'onda vera.
const BAR_WEIGHTS = [0.45, 0.8, 1, 0.8, 0.45];
const BAR_MIN_HEIGHT = 3.5;
const BAR_MAX_GROWTH = 14.5;

/// Il livello arriva dal backend a intervalli discreti. Seguirlo cosi com'e produce
/// barre a scatti: inseguirlo a ogni frame con una salita rapida e una discesa lenta
/// da il movimento continuo che ci si aspetta da una forma d'onda.
function useSmoothLevel(target, active) {
  const [level, setLevel] = useState(0);
  const currentRef = useRef(0);
  const targetRef = useRef(0);
  const frameRef = useRef(null);

  targetRef.current = active ? target : 0;

  useEffect(() => {
    const tick = () => {
      const current = currentRef.current;
      const goal = targetRef.current;
      // Salire in fretta fa sentire la voce reattiva, scendere piano evita che le
      // barre crollino nelle pause fra una sillaba e l'altra.
      const factor = goal > current ? 0.45 : 0.12;
      const next = current + (goal - current) * factor;

      currentRef.current = Math.abs(next - goal) < 0.001 ? goal : next;
      setLevel(currentRef.current);
      frameRef.current = window.requestAnimationFrame(tick);
    };

    frameRef.current = window.requestAnimationFrame(tick);

    return () => {
      if (frameRef.current) {
        window.cancelAnimationFrame(frameRef.current);
      }
    };
  }, []);

  return level;
}

function Waveform({ level, tint, active }) {
  // La radice apre i valori bassi, dove sta il parlato normale, senza far saturare
  // le barre appena si alza la voce.
  const amplitude = active ? Math.min(1, Math.sqrt(Math.max(0, level)) * 1.85) : 0;

  return (
    <div className="flex h-full items-center justify-center gap-[3.5px]" aria-hidden="true">
      {BAR_WEIGHTS.slice(0, BARS).map((weight, index) => {
        const height = BAR_MIN_HEIGHT + amplitude * weight * BAR_MAX_GROWTH;

        return (
          <span
            key={index}
            style={{
              width: "3px",
              height: `${height}px`,
              borderRadius: "999px",
              background: `rgb(${tint})`,
              opacity: active ? 0.92 : 0.45,
              // Solo l'altezza si anima, ed e gia interpolata a monte: qui basta
              // smussare i micro salti fra un frame e l'altro.
              transition: "opacity 200ms ease, background 260ms ease",
            }}
          />
        );
      })}
    </div>
  );
}

function Spinner({ tint }) {
  return (
    <span
      className="animate-spin-slow"
      style={{
        width: "12px",
        height: "12px",
        borderRadius: "999px",
        border: `1.5px solid rgba(${tint}, 0.22)`,
        borderTopColor: `rgb(${tint})`,
      }}
      aria-hidden="true"
    />
  );
}

function PillContent({ phase, level, message, tint }) {
  if (phase === "error") {
    return (
      <span
        className="truncate px-1 text-center"
        style={{
          fontSize: "11px",
          lineHeight: 1,
          fontWeight: 500,
          color: "rgba(236, 239, 234, 0.92)",
          letterSpacing: "0.01em",
        }}
      >
        {message || "Qualcosa non ha funzionato"}
      </span>
    );
  }

  if (phase === "transcribing" || phase === "rewriting" || phase === "pasting") {
    return <Spinner tint={tint} />;
  }

  return <Waveform level={level} tint={tint} active={phase === "recording"} />;
}

function RecorderBubble() {
  const [bubbleState, setBubbleState] = useState(DEFAULT_BUBBLE_STATE);
  const [entered, setEntered] = useState(false);
  const savePositionTimerRef = useRef(null);
  const phase = bubbleState.phase || "idle";
  const size = useMemo(() => getBubbleWindowSize(phase), [phase]);
  const tint = PHASE_TINT[phase] || PHASE_TINT.idle;
  const isRecording = phase === "recording" || phase === "starting";
  const level = useSmoothLevel(bubbleState.audioLevel, phase === "recording");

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
    // Il segno sul documento arriva da main.jsx, ma qui siamo certi di essere la pill:
    // vale la pena azzerare lo sfondo anche da qui, perche un rettangolo opaco sopra
    // tutte le finestre e il difetto piu visibile che questa app possa avere.
    document.documentElement.dataset.surface = "bubble";
    document.documentElement.style.background = "transparent";
    document.documentElement.style.backgroundImage = "none";
    document.body.style.background = "transparent";
    document.body.style.backgroundImage = "none";
    document.body.style.overflow = "hidden";
    document.body.style.userSelect = "none";
    document.body.style.cursor = "default";
    logDebug("Bubble mounted");

    return () => {
      logDebug("Bubble unmounted");
      document.documentElement.style.background = "";
      document.documentElement.style.backgroundImage = "";
      document.body.style.background = "";
      document.body.style.backgroundImage = "";
      document.body.style.overflow = "";
      document.body.style.userSelect = "";
      document.body.style.cursor = "";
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

  return (
    <div
      className="flex h-screen w-screen items-center justify-center"
      style={{ background: "transparent" }}
    >
      <div
        role="presentation"
        onMouseDown={handleMouseDown}
        className="flex items-center justify-center"
        style={{
          // Piccola a riposo, appena piu larga mentre registra: la crescita e il
          // segnale che l'app sta ascoltando, e arriva prima di qualsiasi testo.
          height: isRecording ? "28px" : "24px",
          minWidth: phase === "error" ? "auto" : isRecording ? "84px" : "62px",
          maxWidth: "100%",
          padding: "0 12px",
          borderRadius: "999px",
          background: "rgba(16, 18, 21, 0.78)",
          border: "0.5px solid rgba(255, 255, 255, 0.14)",
          boxShadow: `0 4px 16px rgba(0, 0, 0, 0.28), 0 0 0 0.5px rgba(0, 0, 0, 0.35), 0 0 20px rgba(${tint}, ${isRecording ? 0.18 : 0})`,
          backdropFilter: "blur(24px) saturate(180%)",
          WebkitBackdropFilter: "blur(24px) saturate(180%)",
          opacity: entered ? 1 : 0,
          transform: entered ? "translateY(0) scale(1)" : "translateY(8px) scale(0.86)",
          // Una sola curva per tutto, senza rimbalzo: il movimento resta calmo e
          // l'occhio non lo rincorre mentre si sta parlando.
          transition:
            "height 320ms cubic-bezier(0.32, 0.72, 0, 1), min-width 320ms cubic-bezier(0.32, 0.72, 0, 1), opacity 200ms cubic-bezier(0.32, 0.72, 0, 1), transform 320ms cubic-bezier(0.32, 0.72, 0, 1), box-shadow 320ms ease",
          cursor: "default",
        }}
        data-tauri-drag-region
      >
        <PillContent phase={phase} level={level} message={bubbleState.message} tint={tint} />
      </div>
    </div>
  );
}

export default RecorderBubble;
