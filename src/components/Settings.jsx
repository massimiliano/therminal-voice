import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  disable as disableAutostart,
  enable as enableAutostart,
  isEnabled as isAutostartEnabled,
} from "@tauri-apps/plugin-autostart";
import { getCurrentWindow } from "@tauri-apps/api/window";
import History from "./History";
import Stats from "./Stats";
import UsageAnalytics from "./UsageAnalytics";
import { useRecorder } from "../hooks/useRecorder";
import { wavDurationMs } from "../hooks/useNativeRecorder";
import { useI18n } from "../i18n/useI18n";
import {
  DEFAULT_SETTINGS_SECTIONS,
  REWRITE_PROMPT_PLACEHOLDER,
  REWRITE_MODELS,
  TRANSCRIPTION_LANGUAGES,
  UI_LANGUAGES,
  WHISPER_MODELS,
} from "../lib/constants";
import { listAudioInputDevices } from "../lib/audioDevices";
import { formatShortcut, IS_MAC } from "../lib/platform";
import {
  ensureBubbleWindow,
  publishBubbleState,
  resetBubbleWindowPosition,
} from "../lib/bubbleWindow";
import { logDebug } from "../lib/debugLog";
import { rewrite, transcribe, testGroqConnection } from "../lib/groq";
import { useSettingsStore } from "../stores/settingsStore";
import { useStatsStore } from "../stores/statsStore";

const MODIFIER_KEYS = IS_MAC
  ? ["Ctrl", "Shift", "Alt", "Cmd", "Fn"]
  : ["Ctrl", "Shift", "Alt", "Win"];
const settingsWindow = getCurrentWindow();

function normalizeShortcutKey(key) {
  if (key === "Meta" || key === "OS") return IS_MAC ? "Cmd" : "Win";
  if (key === "Control") return "Ctrl";
  if (key === "Alt" || key === "AltGraph") return "Alt";
  if (key === " ") return "Space";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

function buildShortcut(keys) {
  // fn da solo e una scorciatoia valida su Mac: e il gesto di dettatura predefinito.
  if (keys.length === 1 && keys[0] === "Fn") {
    return "Fn";
  }

  if (keys.length < 2) {
    return null;
  }

  const modifiers = MODIFIER_KEYS.filter((key) => keys.includes(key));
  const nonModifiers = keys.filter((key) => !MODIFIER_KEYS.includes(key));

  if (nonModifiers.length > 0) {
    return [...modifiers, nonModifiers[nonModifiers.length - 1]].join("+");
  }

  const trigger = keys[keys.length - 1];
  const prefix = modifiers.filter((key) => key !== trigger);
  return [...prefix, trigger].join("+");
}

const PHASE_META = {
  idle: {
    accentClass: "bg-vp-muted/65",
    chipClass: "border-vp-border text-vp-muted",
  },
  starting: {
    accentClass: "bg-slate-300/90",
    chipClass: "border-slate-300/50 text-slate-200",
  },
  recording: {
    accentClass: "bg-vp-recording",
    chipClass: "border-vp-recording/50 text-vp-recording",
  },
  transcribing: {
    accentClass: "bg-vp-gold",
    chipClass: "border-vp-gold/50 text-vp-gold",
  },
  rewriting: {
    accentClass: "bg-vp-accent",
    chipClass: "border-vp-accent/50 text-vp-accent-bright",
  },
  pasting: {
    accentClass: "bg-vp-success",
    chipClass: "border-vp-success/50 text-vp-success",
  },
  error: {
    accentClass: "bg-vp-warning",
    chipClass: "border-vp-warning/50 text-vp-warning",
  },
};

/// Sotto questa soglia il gesto e stato un tocco, non una dettatura.
const MIN_RECORDING_MS = 400;
/// Quanto resta a schermo un messaggio di errore prima che la pill si richiuda.
const ERROR_DISPLAY_MS = 3000;
/// Nessuno detta ininterrottamente per cinque minuti: oltre, e un gesto rimasto appeso.
const MAX_RECORDING_MS = 5 * 60 * 1000;
/// Un webm/opus senza frame audio pesa poche centinaia di byte.
const MIN_AUDIO_BYTES = 1200;

const ACTIVE_PHASES = new Set(["starting", "recording", "transcribing", "rewriting", "pasting"]);
const PHASE_WAVE = {
  idle: [3, 4, 5, 4, 3, 2],
  starting: [3, 5, 6, 6, 5, 3],
  transcribing: [4, 7, 5, 8, 6, 4],
  rewriting: [3, 5, 8, 6, 5, 3],
  pasting: [3, 5, 6, 5, 4, 3],
  error: [6, 2, 6, 2, 6, 2],
};

function formatRecordingTime(ms) {
  const totalSeconds = Math.floor(ms / 1000);
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function Waveform({ level, accentClass, phase }) {
  const heights =
    phase === "recording"
      ? [0.38, 0.58, 0.82, 1, 0.76, 0.5].map((factor) => {
          const base = 5;
          const amplitude = Math.min(level * 85, 22);
          return Math.round(base + amplitude * factor);
        })
      : (PHASE_WAVE[phase] ?? PHASE_WAVE.idle);

  return (
    <div className="flex h-12 items-center justify-center gap-[4px]" aria-hidden="true">
      {heights.map((height, index) => (
        <span
          key={index}
          className={`w-[4px] rounded-full ${accentClass} ${phase === "recording" || phase === "transcribing" ? "animate-wave" : ""}`}
          style={{
            height: `${height}px`,
            opacity: 0.5 + index * 0.06,
            animationDelay: `${index * 90}ms`,
          }}
        />
      ))}
    </div>
  );
}

function Section({ id, eyebrow, title, description, children, aside, isOpen, onToggle }) {
  return (
    <section className="vp-panel p-6 lg:p-7">
      <button
        type="button"
        onClick={onToggle}
        aria-expanded={isOpen}
        aria-controls={id}
        className="w-full cursor-pointer text-left transition duration-200 hover:text-vp-text"
      >
        <div className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-5 xl:grid-cols-12 xl:items-start">
          <div className="min-w-0 xl:col-span-8">
            <p className="vp-eyebrow">{eyebrow}</p>
            <h2 className="mt-3 text-2xl font-semibold tracking-tight text-vp-text">{title}</h2>
            {description ? (
              <p className="mt-3 max-w-3xl text-sm leading-7 text-vp-muted xl:max-w-none">
                {description}
              </p>
            ) : null}
          </div>
          <div className="flex items-start justify-self-end gap-4 xl:col-span-4 xl:justify-end">
            {aside ? <div className="shrink-0">{aside}</div> : null}
            <span className="flex h-11 w-11 items-center justify-center rounded-full border border-vp-border bg-vp-bg/80 text-vp-muted">
              <svg
                viewBox="0 0 24 24"
                aria-hidden="true"
                className={`h-5 w-5 transition-transform duration-200 ${isOpen ? "rotate-180" : ""}`}
              >
                <path
                  d="M6 9l6 6 6-6"
                  fill="none"
                  stroke="currentColor"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeWidth="1.8"
                />
              </svg>
            </span>
          </div>
        </div>
      </button>
      {isOpen ? <div id={id} className="mt-6">{children}</div> : null}
    </section>
  );
}

function InputShell({ label, hint, action, children }) {
  return (
    <div className="vp-input-shell">
      <div className="mb-3 flex items-start justify-between gap-3">
        <div>
          <label className="block text-xs uppercase tracking-[0.2em] text-vp-muted">{label}</label>
          {hint ? <p className="mt-1 text-xs text-vp-muted/80">{hint}</p> : null}
        </div>
        {action}
      </div>
      {children}
    </div>
  );
}

function Toggle({ checked, onClick, disabled = false }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`relative h-9 w-16 cursor-pointer rounded-full border transition duration-200 ${
        checked
          ? "border-vp-accent/70 bg-vp-accent/90 shadow-[0_0_24px_rgba(98,216,200,0.22)]"
          : "border-vp-border bg-vp-border/70"
      } ${disabled ? "cursor-not-allowed opacity-50" : ""}`}
    >
      <span
        className={`absolute top-1 h-7 w-7 rounded-full bg-white transition duration-200 ${
          checked ? "left-8" : "left-1"
        }`}
      />
    </button>
  );
}

const MAC_GESTURE_PRESETS = [
  { value: "Fn", labelKey: "settings.gestures.fn" },
  { value: "Ctrl+Alt", labelKey: "settings.gestures.ctrlAlt" },
  { value: "Cmd+Alt", labelKey: "settings.gestures.cmdAlt" },
  { value: "Ctrl+Shift+D", labelKey: "settings.gestures.combo" },
];

const PERMISSION_TONE = {
  granted: "text-vp-success",
  notDetermined: "text-vp-muted",
  denied: "text-vp-warning",
};

/// Pannello dei permessi macOS. Senza questo, un permesso negato si manifesta solo
/// come "premo il tasto e non succede niente", che e il modo peggiore di fallire.
function MacPermissions() {
  const { t } = useI18n();
  const [permissions, setPermissions] = useState(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setPermissions(await invoke("get_permissions"));
    } catch (error) {
      logDebug(`Lettura permessi fallita: ${error?.message || String(error)}`);
    }
  }, []);

  useEffect(() => {
    refresh();

    // L'utente concede i permessi in un'altra app: senza polling la schermata resta
    // indietro e sembra che non sia successo nulla.
    const timer = window.setInterval(refresh, 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const handleGrantAccessibility = useCallback(async () => {
    setBusy(true);

    try {
      await invoke("request_accessibility_permission");
      await invoke("open_privacy_settings", { pane: "accessibility" });
    } catch (error) {
      logDebug(`Richiesta accessibilita fallita: ${error?.message || String(error)}`);
    } finally {
      setBusy(false);
      await refresh();
    }
  }, [refresh]);

  const handleGrantInputMonitoring = useCallback(async () => {
    setBusy(true);

    try {
      await invoke("request_input_monitoring_permission");
      await invoke("open_privacy_settings", { pane: "inputMonitoring" });
    } catch (error) {
      logDebug(`Richiesta monitoraggio input fallita: ${error?.message || String(error)}`);
    } finally {
      setBusy(false);
      await refresh();
    }
  }, [refresh]);

  const handleActivateListener = useCallback(async () => {
    setBusy(true);

    try {
      await invoke("retry_key_listener");
    } catch (error) {
      logDebug(`Riavvio listener fallito: ${error?.message || String(error)}`);
    } finally {
      setBusy(false);
      await refresh();
    }
  }, [refresh]);

  if (!permissions) {
    return null;
  }

  const accessibilityGranted = permissions.accessibility === "granted";
  // Il gesto e confermato solo quando il tap ha davvero visto passare dei tasti:
  // i permessi da soli non bastano a dirlo, e neanche il tap creato con successo.
  const listenerReady = permissions.keyListenerRunning && permissions.keyListenerReceiving;

  return (
    <div className="vp-card space-y-4 p-4">
      <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
        {t("settings.permissions.title")}
      </p>

      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <p className="text-sm font-semibold text-vp-text">
              {t("settings.permissions.inputMonitoring")}
            </p>
            <p className="mt-1 text-sm leading-6 text-vp-muted">
              {t("settings.permissions.inputMonitoringDescription")}
            </p>
          </div>
          <span
            className={`text-xs uppercase tracking-[0.2em] ${PERMISSION_TONE[permissions.inputMonitoring]}`}
          >
            {t(`settings.permissions.states.${permissions.inputMonitoring}`)}
          </span>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <p className="text-sm font-semibold text-vp-text">
              {t("settings.permissions.accessibility")}
            </p>
            <p className="mt-1 text-sm leading-6 text-vp-muted">
              {t("settings.permissions.accessibilityDescription")}
            </p>
          </div>
          <span
            className={`text-xs uppercase tracking-[0.2em] ${PERMISSION_TONE[permissions.accessibility]}`}
          >
            {t(`settings.permissions.states.${permissions.accessibility}`)}
          </span>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <p className="text-sm font-semibold text-vp-text">
              {t("settings.permissions.microphone")}
            </p>
            <p className="mt-1 text-sm leading-6 text-vp-muted">
              {t("settings.permissions.microphoneDescription")}
            </p>
          </div>
          <span
            className={`text-xs uppercase tracking-[0.2em] ${PERMISSION_TONE[permissions.microphone]}`}
          >
            {t(`settings.permissions.states.${permissions.microphone}`)}
          </span>
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        {permissions.inputMonitoring !== "granted" ? (
          <button
            type="button"
            className="vp-btn-primary"
            disabled={busy}
            onClick={() => {
              void handleGrantInputMonitoring();
            }}
          >
            {t("settings.permissions.openInputMonitoring")}
          </button>
        ) : null}
        {!accessibilityGranted ? (
          <button
            type="button"
            className={permissions.inputMonitoring === "granted" ? "vp-btn-primary" : "vp-btn-secondary"}
            disabled={busy}
            onClick={() => {
              void handleGrantAccessibility();
            }}
          >
            {t("settings.permissions.openAccessibility")}
          </button>
        ) : null}
        {permissions.microphone !== "granted" ? (
          <button
            type="button"
            className="vp-btn-secondary"
            onClick={() => {
              void invoke("open_privacy_settings", { pane: "microphone" });
            }}
          >
            {t("settings.permissions.openMicrophone")}
          </button>
        ) : null}
        {accessibilityGranted && !permissions.keyListenerRunning ? (
          <button
            type="button"
            className="vp-btn-primary"
            disabled={busy}
            onClick={() => {
              void handleActivateListener();
            }}
          >
            {t("settings.permissions.activateListener")}
          </button>
        ) : null}
      </div>

      <p className={`text-sm leading-6 ${listenerReady ? "text-vp-success" : "text-vp-muted"}`}>
        {listenerReady
          ? t("settings.permissions.listenerReady")
          : t("settings.permissions.listenerStopped")}
      </p>
    </div>
  );
}

function Settings() {
  const { t } = useI18n();
  const settings = useSettingsStore((state) => state);
  const setStartShortcut = useSettingsStore((state) => state.setStartShortcut);
  const setStopShortcut = useSettingsStore((state) => state.setStopShortcut);
  const setAudioInputDeviceId = useSettingsStore((state) => state.setAudioInputDeviceId);
  const setUiLanguage = useSettingsStore((state) => state.setUiLanguage);
  const settingsSections = useSettingsStore((state) => state.settingsSections);
  const toggleSettingsSection = useSettingsStore((state) => state.toggleSettingsSection);
  const { start, stop, audioLevel, isRecording } = useRecorder(settings.audioInputDeviceId);
  const [showApiKey, setShowApiKey] = useState(false);
  const [testState, setTestState] = useState({ status: "idle", message: "" });
  const [shortcutCaptureTarget, setShortcutCaptureTarget] = useState(null);
  const [capturePreview, setCapturePreview] = useState("");
  const [audioDevices, setAudioDevices] = useState([]);
  const [audioDevicesLoading, setAudioDevicesLoading] = useState(false);
  const [audioDevicesError, setAudioDevicesError] = useState("");
  const [phase, setPhase] = useState("idle");
  const [errorMessage, setErrorMessage] = useState("");
  const [recordingMs, setRecordingMs] = useState(0);
  const [lastTranscript, setLastTranscript] = useState("");
  const [lastPipelineMessage, setLastPipelineMessage] = useState("");
  const [startupEnabled, setStartupEnabled] = useState(false);
  const [startupLoading, setStartupLoading] = useState(false);
  const [startupError, setStartupError] = useState("");
  const [bubbleResetLoading, setBubbleResetLoading] = useState(false);
  const [bubbleResetMessage, setBubbleResetMessage] = useState("");

  const errorTimerRef = useRef(null);
  const recordingStartedAtRef = useRef(null);
  const recordingTickRef = useRef(null);
  const phaseRef = useRef("idle");
  const bubbleEmitTimerRef = useRef(null);
  const bubbleStateRef = useRef({ phase: "idle", audioLevel: 0, recordingMs: 0 });
  const settingsRef = useRef({
    apiKey: settings.apiKey,
    whisperModel: settings.whisperModel,
    rewriteModel: settings.rewriteModel,
    language: settings.language,
    rewriteEnabled: settings.rewriteEnabled,
    rewritePrompt: settings.rewritePrompt,
  });
  const recorderActionsRef = useRef({ start, stop });
  const startPendingRef = useRef(false);
  const stopPendingRef = useRef(false);
  const cancelPendingRef = useRef(false);
  const isWindowsRuntime =
    typeof navigator !== "undefined" && navigator.userAgent.toLowerCase().includes("windows");

  const liveCopy = settings.uiLanguage === "it"
    ? {
        eyebrow: "Live",
        title: "Debug",
        description:
          "",
        start: "Avvia registrazione",
        stop: "Ferma e trascrivi",
        shortcutHint:
          "Se avvio e stop coincidono, tieni premuto per registrare e rilascia per fermare. Se sono diverse, una avvia e l'altra ferma alla pressione.",
        lastTranscript: "Ultimo testo",
        noTranscript: "Nessuna trascrizione ancora.",
      }
    : {
        eyebrow: "Live",
        title: "Debug",
        description:
          "",
        start: "Start recording",
        stop: "Stop and transcribe",
        shortcutHint:
          "If start and stop match, hold to record and release to stop. If they differ, one starts and the other stops on press.",
        lastTranscript: "Last text",
        noTranscript: "No transcription yet.",
      };

  useEffect(() => {
    let disposed = false;
    let unlistenClose;

    const bindClose = async () => {
      const cleanup = await settingsWindow.onCloseRequested(async (event) => {
        event.preventDefault();
        await settingsWindow.hide();
      });

      if (disposed) {
        cleanup();
        return;
      }

      unlistenClose = cleanup;
    };

    bindClose().catch((error) => {
      logDebug(`Settings close listener binding failed: ${error?.message || String(error)}`);
    });

    return () => {
      disposed = true;
      unlistenClose?.();
    };
  }, []);

  useEffect(() => {
    logDebug("Settings mounted");
    ensureBubbleWindow().catch((error) => {
      logDebug(`Bubble window initialization failed: ${error?.message || String(error)}`);
    });

    return () => {
      logDebug("Settings unmounted");
      window.clearTimeout(errorTimerRef.current);
      window.clearTimeout(bubbleEmitTimerRef.current);
      bubbleEmitTimerRef.current = null;
      if (recordingTickRef.current) {
        window.clearInterval(recordingTickRef.current);
        recordingTickRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    phaseRef.current = phase;
    logDebug(`Settings phase=${phase}`);
  }, [phase]);

  useEffect(() => {
    bubbleStateRef.current = {
      phase,
      audioLevel,
      recordingMs,
      message: phase === "error" ? errorMessage : "",
    };
  }, [audioLevel, errorMessage, phase, recordingMs]);

  // La fase decide se la pill debba comparire o sparire: va pubblicata subito e
  // sempre. Mescolarla con gli aggiornamenti del livello audio la esponeva al loro
  // throttling, e bastava che un cambio venisse assorbito perche la pill smettesse
  // di mostrarsi per tutte le dettature successive.
  useEffect(() => {
    window.clearTimeout(bubbleEmitTimerRef.current);
    bubbleEmitTimerRef.current = null;

    publishBubbleState(bubbleStateRef.current).catch((error) => {
      logDebug(`Bubble publish failed: ${error?.message || String(error)}`);
    });
  }, [errorMessage, phase]);

  // Il livello audio invece cambia a ogni frame: qui il throttling serve, e perdere
  // un aggiornamento significa solo una barra ferma per quaranta millesimi.
  useEffect(() => {
    if (phase !== "recording" || bubbleEmitTimerRef.current) {
      return;
    }

    bubbleEmitTimerRef.current = window.setTimeout(() => {
      bubbleEmitTimerRef.current = null;
      publishBubbleState(bubbleStateRef.current).catch((error) => {
        logDebug(`Bubble publish failed: ${error?.message || String(error)}`);
      });
    }, 40);
  }, [audioLevel, phase, recordingMs]);

  useEffect(() => {
    settingsRef.current = {
      apiKey: settings.apiKey,
      whisperModel: settings.whisperModel,
      rewriteModel: settings.rewriteModel,
      language: settings.language,
      rewriteEnabled: settings.rewriteEnabled,
      rewritePrompt: settings.rewritePrompt,
    };
  }, [
    settings.apiKey,
    settings.whisperModel,
    settings.rewriteModel,
    settings.language,
    settings.rewriteEnabled,
    settings.rewritePrompt,
  ]);

  useEffect(() => {
    recorderActionsRef.current = { start, stop };
  }, [start, stop]);

  useEffect(() => {
    if (phase !== "recording") {
      if (recordingTickRef.current) {
        window.clearInterval(recordingTickRef.current);
        recordingTickRef.current = null;
      }
      if (phase === "idle") {
        setRecordingMs(0);
      }
      return;
    }

    const tick = () => {
      if (!recordingStartedAtRef.current) {
        return;
      }

      const elapsed = Date.now() - recordingStartedAtRef.current;
      setRecordingMs(elapsed);

      // Rete di sicurezza: se il rilascio del tasto va perso, senza questo la
      // registrazione resta aperta per sempre e l'app sembra bloccata.
      if (elapsed > MAX_RECORDING_MS) {
        logDebug("Registrazione chiusa d'ufficio: durata massima superata");
        void requestRecordingStopRef.current();
      }
    };

    tick();
    recordingTickRef.current = window.setInterval(tick, 200);

    return () => {
      if (recordingTickRef.current) {
        window.clearInterval(recordingTickRef.current);
        recordingTickRef.current = null;
      }
    };
  }, [phase]);

  const showError = useCallback(async (message) => {
    logDebug(`Settings showError: ${message}`);
    setErrorMessage(message);
    setLastPipelineMessage(message);
    setPhase("error");

    window.clearTimeout(errorTimerRef.current);
    errorTimerRef.current = window.setTimeout(() => {
      errorTimerRef.current = null;

      // Solo se l'errore e ancora quello che stiamo mostrando. Senza questo
      // controllo il timer di un errore vecchio interrompe la dettatura appena
      // iniziata, tre secondi dopo, mentre l'utente sta ancora parlando: la fase
      // torna a "idle" e il rilascio del tasto viene poi ignorato.
      if (phaseRef.current === "error") {
        setPhase("idle");
      }
    }, ERROR_DISPLAY_MS);
  }, []);

  const handleRecordingStop = useCallback(async () => {
    try {
      const recordingDurationMs = Math.max(0, Date.now() - (recordingStartedAtRef.current ?? Date.now()));
      logDebug(`Settings handleRecordingStop started durationMs=${recordingDurationMs}`);
      setPhase("transcribing");
      setLastPipelineMessage("");

      let audioBlob;

      try {
        audioBlob = await recorderActionsRef.current.stop();
      } catch (error) {
        if (error?.message === "SILENCE") {
          throw new Error(t("errors.noSpeech"));
        }

        throw error;
      }

      logDebug(`Settings audio blob ready size=${audioBlob.size}`);

      // Con la registrazione nativa la durata vera sta nel file: il cronometro
      // dell'interfaccia puo sbagliare, perche una finestra nascosta viene rallentata.
      const capturedMs =
        audioBlob.type === "audio/wav" ? wavDurationMs(audioBlob.size) : recordingDurationMs;

      // Un tocco al gesto invece di una tenuta produce un file senza campioni utili, e
      // l'API risponde "could not process file". Meglio dirlo qui, con parole utili,
      // che far viaggiare un file inutile e mostrare l'errore del server.
      if (capturedMs < MIN_RECORDING_MS || audioBlob.size < MIN_AUDIO_BYTES) {
        logDebug(
          `Settings registrazione troppo breve: durata=${Math.round(capturedMs)}ms size=${audioBlob.size}`,
        );
        throw new Error(t("errors.recordingTooShort"));
      }

      const currentSettings = settingsRef.current;

      if (!currentSettings.apiKey.trim()) {
        throw new Error(t("errors.missingApiKey"));
      }

      const transcriptionStartedAt = performance.now();
      const transcription = await transcribe(
        audioBlob,
        currentSettings.apiKey.trim(),
        currentSettings.whisperModel,
        currentSettings.language,
      );
      const transcriptionMs = Math.round(performance.now() - transcriptionStartedAt);
      logDebug(
        `Settings transcribe success ms=${transcriptionMs} textLength=${transcription.text?.length ?? 0}`,
      );

      let finalText = transcription.text?.trim() || "";
      let rewriteMs = 0;

      if (!finalText) {
        throw new Error(t("errors.noSpeech"));
      }

      if (currentSettings.rewriteEnabled) {
        setPhase("rewriting");
        const rewriteStartedAt = performance.now();
        finalText = await rewrite(
          finalText,
          currentSettings.apiKey.trim(),
          currentSettings.rewriteModel,
          currentSettings.rewritePrompt,
        );
        rewriteMs = Math.round(performance.now() - rewriteStartedAt);
        logDebug(`Settings rewrite success ms=${rewriteMs} textLength=${finalText?.length ?? 0}`);
      }

      finalText = finalText.trim();

      if (!finalText) {
        throw new Error(t("errors.emptyTranscription"));
      }

      setLastTranscript(finalText);
      setPhase("pasting");
      setLastPipelineMessage("");
      await invoke("set_and_paste", { text: finalText });
      // Le statistiche le ricalcola il backend dallo storico ed emette stats-updated.
      await invoke("save_history_entry", {
        payload: {
          text: finalText,
          wordCount: finalText.split(/\s+/).filter(Boolean).length,
          recordingMs:
            transcription.duration > 0
              ? Math.round(transcription.duration * 1000)
              : recordingDurationMs,
          rewriteMs,
          transcriptionMs,
        },
      }).catch(() => null);

      setLastPipelineMessage(
        settings.uiLanguage === "it" ? "Trascrizione completata." : "Transcription completed.",
      );
      setPhase("idle");
      logDebug("Settings handleRecordingStop completed successfully");
    } catch (error) {
      await invoke("restore_clipboard").catch(() => null);
      logDebug(`Settings handleRecordingStop failed: ${error?.message || String(error)}`);
      await showError(error.message || t("errors.processingFailed"));
    } finally {
      recordingStartedAtRef.current = null;
    }
  }, [settings.uiLanguage, showError, t]);

  const handleRecordingStart = useCallback(async () => {
    // La condizione guarda solo la fase e l'avvio in corso. Includere anche lo stato
    // interno del registratore sembrava piu prudente ed era il contrario: bastava che
    // quel valore restasse indietro una volta perche ogni dettatura successiva venisse
    // rifiutata, senza che nulla lo dicesse all'utente.
    if (ACTIVE_PHASES.has(phaseRef.current) || startPendingRef.current) {
      logDebug(
        `Settings recording start ignored because workflow is already active (fase ${phaseRef.current})`,
      );
      return;
    }

    startPendingRef.current = true;
    stopPendingRef.current = false;
    cancelPendingRef.current = false;
    // Una nuova dettatura chiude il discorso con l'errore precedente: lasciare vivo
    // quel timer significa vederselo arrivare addosso a meta frase.
    window.clearTimeout(errorTimerRef.current);
    errorTimerRef.current = null;
    setPhase("starting");
    setErrorMessage("");
    setLastPipelineMessage("");

    try {
      await invoke("save_clipboard");
      logDebug("Settings clipboard saved before recording");
      await recorderActionsRef.current.start();
      recordingStartedAtRef.current = Date.now();
      setPhase("recording");
      logDebug("Settings frontend recording phase entered");

      // L'annullamento ha la precedenza: se e arrivato mentre partivamo, quell'audio
      // non va trascritto anche se nel frattempo e arrivato pure uno stop.
      if (cancelPendingRef.current) {
        cancelPendingRef.current = false;
        stopPendingRef.current = false;
        startPendingRef.current = false;
        logDebug("Settings: annullamento in coda applicato dopo l'avvio");
        await handleRecordingCancelRef.current();
      } else if (stopPendingRef.current) {
        stopPendingRef.current = false;
        logDebug("Settings stop arrived early, handling pending stop");
        await handleRecordingStop();
      }
    } catch (error) {
      logDebug(`Settings recording start failed: ${error?.message || String(error)}`);
      await showError(error.message || t("errors.microphonePermissionDenied"));
    } finally {
      startPendingRef.current = false;
    }
  }, [handleRecordingStop, isRecording, showError, t]);

  // fn premuto come parte di fn+F1 o fn+backspace non e una dettatura: si butta
  // l'audio, si ripristina la clipboard e non si chiama nessuna API.
  const handleRecordingCancel = useCallback(async () => {
    if (startPendingRef.current) {
      cancelPendingRef.current = true;
      logDebug("Annullamento in coda: l'avvio e ancora in corso");
      return;
    }

    logDebug(`Registrazione annullata da combinazione di tasti (fase ${phaseRef.current})`);

    // Il registratore va fermato comunque, anche se la fase non e ancora "recording":
    // uscire di qui lasciandolo acceso lo bloccherebbe per tutte le dettature
    // successive, ed e un guasto che non da alcun segnale.
    try {
      await recorderActionsRef.current.stop();
    } catch (error) {
      logDebug(`Stop del recorder in annullamento fallito: ${error?.message || String(error)}`);
    }

    await invoke("restore_clipboard").catch(() => null);
    recordingStartedAtRef.current = null;
    setRecordingMs(0);
    setPhase("idle");
  }, []);

  // handleRecordingStart deve poter annullare senza dipendere da handleRecordingCancel,
  // che a sua volta verrebbe ricreato a ogni cambio di fase.
  const handleRecordingCancelRef = useRef(handleRecordingCancel);
  const handleRecordingStartRef = useRef(() => Promise.resolve());
  const requestRecordingStopRef = useRef(() => Promise.resolve());

  useEffect(() => {
    handleRecordingCancelRef.current = handleRecordingCancel;
  }, [handleRecordingCancel]);

  useEffect(() => {
    handleRecordingStartRef.current = handleRecordingStart;
  }, [handleRecordingStart]);

  const requestRecordingStop = useCallback(async () => {
    if (startPendingRef.current) {
      stopPendingRef.current = true;
      logDebug("Settings manual stop queued because start is still pending");
      return;
    }

    if (phaseRef.current !== "recording") {
      logDebug(`Settings manual stop ignored because phase=${phaseRef.current}`);
      return;
    }

    await handleRecordingStop();
  }, [handleRecordingStop]);

  useEffect(() => {
    requestRecordingStopRef.current = requestRecordingStop;
  }, [requestRecordingStop]);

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

    const bindListeners = async () => {
      logDebug("Settings binding recording-start and recording-stop listeners");
      const unlistenStart = await listen("recording-start", async () => {
        if (disposed) {
          return;
        }

        logDebug("Settings recording-start event received");
        await handleRecordingStartRef.current();
      });
      addCleanup(unlistenStart);

      const unlistenStop = await listen("recording-stop", async () => {
        if (disposed) {
          return;
        }

        logDebug("Settings recording-stop event received");
        if (startPendingRef.current) {
          stopPendingRef.current = true;
          logDebug("Settings recording-stop queued because start is still pending");
          return;
        }

        if (phaseRef.current !== "recording") {
          logDebug(`Settings recording-stop ignored because phase=${phaseRef.current}`);
          return;
        }

        await requestRecordingStopRef.current();
      });
      addCleanup(unlistenStop);

      const unlistenCancel = await listen("recording-cancel", async () => {
        if (disposed) {
          return;
        }

        logDebug("Settings recording-cancel event received");
        await handleRecordingCancelRef.current();
      });
      addCleanup(unlistenCancel);
    };

    bindListeners().catch((error) => {
      logDebug(`Settings recording listener binding failed: ${error?.message || String(error)}`);
    });

    return () => {
      disposed = true;
      cleanupFns.forEach((cleanup) => cleanup());
    };
    // Nessuna dipendenza: i listener vengono registrati una volta sola e leggono
    // le callback aggiornate dai ref. Legarli alle funzioni significherebbe
    // sganciarli e riagganciarli a ogni cambio di fase, cioe proprio mentre la
    // dettatura e in corso, con il rischio di perdere il rilascio del tasto.
  }, []);

  useEffect(() => {
    let active = true;

    const loadDevices = async () => {
      setAudioDevicesLoading(true);
      setAudioDevicesError("");

      try {
        const devices = await listAudioInputDevices();
        if (active) {
          setAudioDevices(devices);
        }
      } catch (error) {
        if (active) {
          setAudioDevices([]);
          setAudioDevicesError(error.message || t("errors.unableLoadMicrophones"));
        }
      } finally {
        if (active) {
          setAudioDevicesLoading(false);
        }
      }
    };

    loadDevices();

    return () => {
      active = false;
    };
  }, [t]);

  useEffect(() => {
    let active = true;

    // Il plugin autostart supporta anche macOS con un LaunchAgent, gia configurato
    // in lib.rs: l'unico motivo per cui la sezione era nascosta era il controllo
    // sullo userAgent.
    if (!isWindowsRuntime && !IS_MAC) {
      setStartupLoading(false);
      setStartupError("");
      return undefined;
    }

    const loadStartupStatus = async () => {
      setStartupLoading(true);
      setStartupError("");

      try {
        const enabled = await isAutostartEnabled();
        if (active) {
          setStartupEnabled(Boolean(enabled));
        }
      } catch (error) {
        if (active) {
          setStartupError(error.message || t("errors.processingFailed"));
        }
      } finally {
        if (active) {
          setStartupLoading(false);
        }
      }
    };

    loadStartupStatus();

    return () => {
      active = false;
    };
  }, [isWindowsRuntime, t]);

  useEffect(() => {
    if (!navigator.mediaDevices?.addEventListener) {
      return undefined;
    }

    const handleDeviceChange = () => {
      listAudioInputDevices()
        .then((devices) => setAudioDevices(devices))
        .catch(() => null);
    };

    navigator.mediaDevices.addEventListener("devicechange", handleDeviceChange);

    return () => {
      navigator.mediaDevices.removeEventListener("devicechange", handleDeviceChange);
    };
  }, []);

  useEffect(() => {
    if (!shortcutCaptureTarget) {
      setCapturePreview("");
      return undefined;
    }

    const pressedKeys = [];

    const handleKeyDown = (event) => {
      event.preventDefault();
      const normalizedKey = normalizeShortcutKey(event.key);

      if (event.repeat || pressedKeys.includes(normalizedKey)) {
        return;
      }

      pressedKeys.push(normalizedKey);
      setCapturePreview(buildShortcut(pressedKeys) || pressedKeys.join("+"));
    };

    const handleKeyUp = async (event) => {
      event.preventDefault();
      const normalizedKey = normalizeShortcutKey(event.key);
      const shortcut = buildShortcut(pressedKeys);

      const index = pressedKeys.indexOf(normalizedKey);
      if (index >= 0) {
        pressedKeys.splice(index, 1);
      }

      if (!shortcut) {
        setCapturePreview(pressedKeys.join("+"));
        return;
      }

      const saveShortcut =
        shortcutCaptureTarget === "start" ? setStartShortcut : setStopShortcut;

      await saveShortcut(shortcut);
      setCapturePreview("");
      setShortcutCaptureTarget(null);
    };

    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("keyup", handleKeyUp);

    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("keyup", handleKeyUp);
    };
  }, [setStartShortcut, setStopShortcut, shortcutCaptureTarget]);

  const toggleStartupOnLogin = useCallback(async () => {
    if (startupLoading) {
      return;
    }

    setStartupLoading(true);
    setStartupError("");

    try {
      if (startupEnabled) {
        await disableAutostart();
        setStartupEnabled(false);
      } else {
        await enableAutostart();
        setStartupEnabled(true);
      }
    } catch (error) {
      setStartupError(error.message || t("errors.processingFailed"));
    } finally {
      setStartupLoading(false);
    }
  }, [startupEnabled, startupLoading, t]);

  // Un preset imposta avvio e stop allo stesso gesto: e la modalita "tieni premuto".
  const applyGesturePreset = useCallback(
    async (shortcut) => {
      await setStartShortcut(shortcut);
      await setStopShortcut(shortcut);
    },
    [setStartShortcut, setStopShortcut],
  );

  const handleBubblePositionReset = useCallback(async () => {
    if (bubbleResetLoading) {
      return;
    }

    setBubbleResetLoading(true);
    setBubbleResetMessage("");

    try {
      await resetBubbleWindowPosition();
      setBubbleResetMessage(t("settings.statuses.bubblePositionReset"));
    } catch (error) {
      logDebug(`Bubble position reset failed: ${error?.message || String(error)}`);
      setBubbleResetMessage(error.message || t("settings.statuses.bubblePositionResetFailed"));
    } finally {
      setBubbleResetLoading(false);
    }
  }, [bubbleResetLoading, t]);

  const selectedMicrophoneLabel =
    audioDevices.find((device) => device.deviceId === settings.audioInputDeviceId)?.label ||
    t("common.defaultDevice");
  const isHoldShortcutMode = settings.startShortcut === settings.stopShortcut;
  const activeUiLanguageLabel = t(`languages.ui.${settings.uiLanguage}`);
  const connectionTone =
    testState.status === "success"
      ? "text-vp-success"
      : testState.status === "error"
        ? "text-vp-warning"
        : "text-vp-muted";
  const testMessage =
    testState.status === "loading"
      ? t("settings.statuses.testing")
      : testState.message;
  const isSectionOpen = (section) =>
    settingsSections?.[section] ?? DEFAULT_SETTINGS_SECTIONS[section];
  const settingsGridClass = "grid grid-cols-1 gap-4 xl:grid-cols-12";
  const phaseMeta = PHASE_META[phase] ?? PHASE_META.idle;
  const phaseLabel = useMemo(() => {
    if (phase === "error") {
      return errorMessage || t("live.states.error");
    }

    return t(`live.states.${phase}`) || phase;
  }, [errorMessage, phase, t]);
  const startupStatusLabel = startupLoading
    ? t("common.loadingEllipsis")
    : startupEnabled
      ? t("settings.statuses.startupOnLoginEnabled")
      : t("settings.statuses.startupOnLoginDisabled");

  return (
    <div className="vp-shell min-h-screen overflow-y-auto px-4 py-4 text-vp-text sm:px-6 lg:px-8">
      <div className="flex w-full flex-col gap-6 pb-6">
        <Section
          id="settings-section-api"
          eyebrow={t("settings.sections.apiEyebrow")}
          title={t("settings.sections.apiTitle")}
          description={t("settings.sections.apiDescription")}
          aside={<span className="vp-pill">{settings.apiKey.trim() ? t("common.ready") : t("common.actionRequired")}</span>}
          isOpen={isSectionOpen("api")}
          onToggle={() => toggleSettingsSection("api")}
        >
          <div className={settingsGridClass}>
            <div className="xl:col-span-8">
              <InputShell label={t("settings.labels.apiKey")} hint={t("settings.labels.apiKeyHint")}>
                <div className="flex flex-col gap-3 sm:flex-row">
                  <input
                    type={showApiKey ? "text" : "password"}
                    value={settings.apiKey}
                    onChange={(event) => settings.setApiKey(event.target.value)}
                    placeholder="gsk_..."
                    className="vp-input"
                  />
                  <button
                    type="button"
                    onClick={() => setShowApiKey((value) => !value)}
                    className="vp-btn-ghost shrink-0"
                  >
                    {showApiKey ? t("common.hide") : t("common.show")}
                  </button>
                </div>
              </InputShell>
            </div>

            <div className="xl:col-span-4">
              <button
                type="button"
                onClick={async () => {
                  if (!settings.apiKey.trim()) {
                    setTestState({ status: "error", message: t("errors.enterApiKeyFirst") });
                    return;
                  }

                  try {
                    setTestState({ status: "loading", message: t("settings.statuses.testing") });
                    await testGroqConnection(settings.apiKey.trim());
                    setTestState({ status: "success", message: t("settings.statuses.connectionSuccessful") });
                  } catch (error) {
                    setTestState({
                      status: "error",
                      message: error.message || t("errors.connectionFailed"),
                    });
                  }
                }}
                className="vp-btn-primary min-h-[84px] w-full"
              >
                {t("settings.actions.testConnection")}
              </button>
            </div>
          </div>

          {testMessage ? <p className={`mt-4 text-sm ${connectionTone}`}>{testMessage}</p> : null}
        </Section>

        <Section
          id="settings-section-shortcut"
          eyebrow={t("settings.sections.shortcutEyebrow")}
          title={t("settings.sections.shortcutTitle")}
          description={t("settings.sections.shortcutDescription")}
          isOpen={isSectionOpen("shortcut")}
          onToggle={() => toggleSettingsSection("shortcut")}
        >
          <div className="space-y-4">
            {IS_MAC ? (
              <div className="vp-card space-y-3 p-4">
                <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
                  {t("settings.labels.gesturePresets")}
                </p>
                <div className="flex flex-wrap gap-2">
                  {MAC_GESTURE_PRESETS.map((preset) => {
                    const isActive =
                      settings.startShortcut === preset.value &&
                      settings.stopShortcut === preset.value;

                    return (
                      <button
                        key={preset.value}
                        type="button"
                        onClick={() => {
                          void applyGesturePreset(preset.value);
                        }}
                        className={`rounded-[18px] border px-4 py-3 text-left transition duration-200 ${
                          isActive
                            ? "border-vp-accent/70 bg-vp-accent/10 text-vp-text"
                            : "border-vp-border/80 bg-vp-bg/60 text-vp-muted hover:border-vp-accent/40 hover:text-vp-text"
                        }`}
                      >
                        <span className="block font-mono text-base text-vp-text">
                          {formatShortcut(preset.value)}
                        </span>
                        <span className="mt-1 block text-xs">{t(preset.labelKey)}</span>
                      </button>
                    );
                  })}
                </div>
                <p className="text-sm leading-6 text-vp-muted">
                  {t("settings.statuses.gesturePresetsHint")}
                </p>
              </div>
            ) : null}
            <div className={settingsGridClass}>
              <div className="vp-card space-y-4 p-4 xl:col-span-6">
                <div className="space-y-2">
                  <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
                    {t("settings.labels.startShortcut")}
                  </p>
                  <div className="rounded-[18px] border border-vp-border/80 bg-vp-bg/80 px-4 py-3 font-mono text-sm text-vp-text">
                    {formatShortcut(settings.startShortcut)}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() =>
                    setShortcutCaptureTarget((value) => (value === "start" ? null : "start"))
                  }
                  className={shortcutCaptureTarget === "start" ? "vp-btn-primary w-full" : "vp-btn-secondary w-full"}
                >
                  {shortcutCaptureTarget === "start"
                    ? t("settings.actions.pressKeys")
                    : t("settings.actions.recordStartShortcut")}
                </button>
                {shortcutCaptureTarget === "start" && capturePreview ? (
                  <p className="text-sm text-vp-accent-bright">
                    {t("settings.statuses.capturing", { shortcut: capturePreview })}
                  </p>
                ) : null}
              </div>

              <div className="vp-card space-y-4 p-4 xl:col-span-6">
                <div className="space-y-2">
                  <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
                    {t("settings.labels.stopShortcut")}
                  </p>
                  <div className="rounded-[18px] border border-vp-border/80 bg-vp-bg/80 px-4 py-3 font-mono text-sm text-vp-text">
                    {formatShortcut(settings.stopShortcut)}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() =>
                    setShortcutCaptureTarget((value) => (value === "stop" ? null : "stop"))
                  }
                  className={shortcutCaptureTarget === "stop" ? "vp-btn-primary w-full" : "vp-btn-secondary w-full"}
                >
                  {shortcutCaptureTarget === "stop"
                    ? t("settings.actions.pressKeys")
                    : t("settings.actions.recordStopShortcut")}
                </button>
                {shortcutCaptureTarget === "stop" && capturePreview ? (
                  <p className="text-sm text-vp-accent-bright">
                    {t("settings.statuses.capturing", { shortcut: capturePreview })}
                  </p>
                ) : null}
              </div>
            </div>
            <p className="text-sm leading-7 text-vp-muted">
              {isHoldShortcutMode
                ? t("settings.statuses.shortcutHoldMode")
                : t("settings.statuses.shortcutSplitMode")}
            </p>
            <p className="text-sm leading-7 text-vp-muted">{t("settings.statuses.supportsShortcut")}</p>
            {IS_MAC ? <MacPermissions /> : null}
            {IS_MAC || isWindowsRuntime ? (
              <div className="vp-card flex flex-col gap-4 p-4 lg:flex-row lg:items-center lg:justify-between">
                <div>
                  <p className="text-sm font-semibold text-vp-text">
                    {t("settings.labels.startupOnLogin")}
                  </p>
                  <p className="mt-1 text-sm leading-6 text-vp-muted">
                    {t("settings.labels.startupOnLoginDescription")}
                  </p>
                  <p className={`mt-3 text-xs uppercase tracking-[0.2em] ${startupError ? "text-vp-warning" : "text-vp-muted"}`}>
                    {startupError || startupStatusLabel}
                  </p>
                </div>
                <Toggle
                  checked={startupEnabled}
                  onClick={() => {
                    void toggleStartupOnLogin();
                  }}
                  disabled={startupLoading}
                />
              </div>
            ) : null}
          </div>
        </Section>

        <Section
          id="settings-section-audio"
          eyebrow={t("settings.sections.audioEyebrow")}
          title={t("settings.sections.audioTitle")}
          description={t("settings.sections.audioDescription")}
          isOpen={isSectionOpen("audio")}
          onToggle={() => toggleSettingsSection("audio")}
        >
          <div className={settingsGridClass}>
            <div className="xl:col-span-6">
              <InputShell label={t("settings.labels.whisperModel")}>
                <select
                  value={settings.whisperModel}
                  onChange={(event) => settings.setWhisperModel(event.target.value)}
                  className="vp-select"
                >
                  {WHISPER_MODELS.map((model) => (
                    <option key={model.id} value={model.id} className="bg-vp-surface">
                      {t(`models.whisper.${model.id}`)}
                    </option>
                  ))}
                </select>
              </InputShell>
            </div>

            <div className="xl:col-span-6">
              <InputShell label={t("settings.labels.transcriptionLanguage")}>
                <select
                  value={settings.language}
                  onChange={(event) => settings.setLanguage(event.target.value)}
                  className="vp-select"
                >
                  {TRANSCRIPTION_LANGUAGES.map((language) => (
                    <option key={language.code} value={language.code} className="bg-vp-surface">
                      {t(`languages.transcription.${language.code}`)}
                    </option>
                  ))}
                </select>
              </InputShell>
            </div>

            <div className="xl:col-span-12">
              <InputShell
                label={t("settings.labels.microphone")}
                hint={t("settings.statuses.currentMicrophone", { label: selectedMicrophoneLabel })}
                action={
                  <button
                    type="button"
                    onClick={async () => {
                      setAudioDevicesLoading(true);
                      setAudioDevicesError("");

                      try {
                        const devices = await listAudioInputDevices();
                        setAudioDevices(devices);
                      } catch (error) {
                        setAudioDevices([]);
                        setAudioDevicesError(error.message || t("errors.unableLoadMicrophones"));
                      } finally {
                        setAudioDevicesLoading(false);
                      }
                    }}
                    className="vp-btn-ghost"
                  >
                    {t("common.refresh")}
                  </button>
                }
              >
                <select
                  value={settings.audioInputDeviceId}
                  onChange={(event) => setAudioInputDeviceId(event.target.value)}
                  className="vp-select"
                  disabled={audioDevicesLoading}
                >
                  <option value="" className="bg-vp-surface">
                    {audioDevicesLoading ? t("settings.statuses.loadingMicrophones") : t("common.defaultDevice")}
                  </option>
                  {audioDevices.map((device) => (
                    <option key={device.deviceId} value={device.deviceId} className="bg-vp-surface">
                      {device.label}
                    </option>
                  ))}
                </select>
                {audioDevicesError ? <p className="mt-3 text-xs text-vp-warning">{audioDevicesError}</p> : null}
              </InputShell>
            </div>
          </div>
        </Section>

        <Section
          id="settings-section-rewrite"
          eyebrow={t("settings.sections.rewriteEyebrow")}
          title={t("settings.sections.rewriteTitle")}
          description={t("settings.sections.rewriteDescription")}
          aside={
            <span className="vp-pill">
              {settings.rewriteEnabled ? t("settings.statuses.rewriteActive") : t("settings.statuses.rewriteOff")}
            </span>
          }
          isOpen={isSectionOpen("rewrite")}
          onToggle={() => toggleSettingsSection("rewrite")}
        >
          <div className="space-y-4">
            <div className="vp-card flex flex-col gap-4 p-4 lg:flex-row lg:items-center lg:justify-between">
              <div>
                <p className="text-sm font-semibold text-vp-text">{t("settings.labels.rewriteBeforePaste")}</p>
                <p className="mt-1 text-sm leading-6 text-vp-muted">
                  {t("settings.labels.rewriteBeforePasteDescription")}
                </p>
              </div>
              <Toggle
                checked={settings.rewriteEnabled}
                onClick={() => settings.setRewriteEnabled(!settings.rewriteEnabled)}
              />
            </div>

            <div className={settingsGridClass}>
              <div className="xl:col-span-12">
                <InputShell label={t("settings.labels.rewriteModel")}>
                  <select
                    value={settings.rewriteModel}
                    onChange={(event) => settings.setRewriteModel(event.target.value)}
                    disabled={!settings.rewriteEnabled}
                    className="vp-select disabled:opacity-50"
                  >
                    {REWRITE_MODELS.map((model) => (
                      <option key={model.id} value={model.id} className="bg-vp-surface">
                        {t(`models.rewrite.${model.id}`)}
                      </option>
                    ))}
                  </select>
                </InputShell>
              </div>

              <div className="xl:col-span-12">
                <InputShell
                  label={t("settings.labels.rewriteTemplate")}
                  hint={t("settings.labels.rewriteTemplateHint", {
                    placeholder: REWRITE_PROMPT_PLACEHOLDER,
                  })}
                  action={
                    <button
                      type="button"
                      onClick={() => settings.resetRewritePrompt()}
                      className="vp-btn-ghost"
                    >
                      {t("common.reset")}
                    </button>
                  }
                >
                  <textarea
                    value={settings.rewritePrompt}
                    onChange={(event) => settings.setRewritePrompt(event.target.value)}
                    disabled={!settings.rewriteEnabled}
                    className="vp-textarea disabled:opacity-50"
                  />
                </InputShell>
              </div>
            </div>
          </div>
        </Section>

        <Section
          id="settings-section-interface"
          eyebrow={t("settings.sections.interfaceEyebrow")}
          title={t("settings.sections.interfaceTitle")}
          description={t("settings.sections.interfaceDescription")}
          aside={<span className="vp-pill">{activeUiLanguageLabel}</span>}
          isOpen={isSectionOpen("interface")}
          onToggle={() => toggleSettingsSection("interface")}
        >
          <div className={settingsGridClass}>
            <div className="xl:col-span-12">
              <InputShell label={t("settings.labels.interfaceLanguage")}>
                <select
                  value={settings.uiLanguage}
                  onChange={(event) => setUiLanguage(event.target.value)}
                  className="vp-select"
                >
                  {UI_LANGUAGES.map((language) => (
                    <option key={language.code} value={language.code} className="bg-vp-surface">
                      {t(`languages.ui.${language.code}`)}
                    </option>
                  ))}
                </select>
              </InputShell>
            </div>

            <div className="xl:col-span-12">
              <div className="vp-card flex flex-col gap-4 p-4 lg:flex-row lg:items-center lg:justify-between">
                <div>
                  <p className="text-sm font-semibold text-vp-text">
                    {t("settings.labels.bubblePosition")}
                  </p>
                  <p className="mt-1 text-sm leading-6 text-vp-muted">
                    {t("settings.labels.bubblePositionDescription")}
                  </p>
                  {bubbleResetMessage ? (
                    <p className="mt-3 text-xs uppercase tracking-[0.2em] text-vp-muted">
                      {bubbleResetMessage}
                    </p>
                  ) : null}
                </div>
                <button
                  type="button"
                  onClick={() => {
                    void handleBubblePositionReset();
                  }}
                  disabled={bubbleResetLoading}
                  className="vp-btn-secondary min-h-[48px] shrink-0 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {bubbleResetLoading
                    ? t("common.loadingEllipsis")
                    : t("settings.actions.resetBubblePosition")}
                </button>
              </div>
            </div>
          </div>
        </Section>

        <Section
          id="settings-section-history"
          eyebrow={t("settings.sections.historyEyebrow")}
          title={t("settings.sections.historyTitle")}
          description={t("settings.sections.historyDescription")}
          isOpen={isSectionOpen("history")}
          onToggle={() => toggleSettingsSection("history")}
        >
          <History />
        </Section>

        <Section
          id="settings-section-metrics"
          eyebrow={t("settings.sections.metricsEyebrow")}
          title={t("settings.sections.metricsTitle")}
          description={t("settings.sections.metricsDescription")}
          isOpen={isSectionOpen("metrics")}
          onToggle={() => toggleSettingsSection("metrics")}
        >
          <Stats />
        </Section>

        <Section
          id="settings-section-analytics"
          eyebrow={t("settings.sections.analyticsEyebrow")}
          title={t("settings.sections.analyticsTitle")}
          description={t("settings.sections.analyticsDescription")}
          isOpen={isSectionOpen("analytics")}
          onToggle={() => toggleSettingsSection("analytics")}
        >
          <UsageAnalytics />
        </Section>

        <Section
          id="settings-section-live"
          eyebrow={liveCopy.eyebrow}
          title={liveCopy.title}
          description={liveCopy.description}
          aside={
            <span className={`rounded-full border px-3 py-1 text-xs uppercase tracking-[0.18em] ${phaseMeta.chipClass}`}>
              {phaseLabel}
            </span>
          }
          isOpen={isSectionOpen("live")}
          onToggle={() => toggleSettingsSection("live")}
        >
          <div className="flex flex-col gap-4">
            <div className="vp-card flex min-h-[184px] flex-col justify-between gap-6 p-5">
              <div>
                <div className="flex flex-wrap gap-2">
                  <span className="vp-pill">
                    {t("settings.labels.startShortcut")}: {settings.startShortcut}
                  </span>
                  {!isHoldShortcutMode ? (
                    <span className="vp-pill">
                      {t("settings.labels.stopShortcut")}: {settings.stopShortcut}
                    </span>
                  ) : null}
                </div>
                <p className="mt-2 text-sm text-vp-muted">{liveCopy.shortcutHint}</p>
              </div>

              <div className="rounded-[20px] border border-vp-border/70 bg-vp-bg/70 px-5 py-5">
                <Waveform level={audioLevel} accentClass={phaseMeta.accentClass} phase={phase} />
              </div>

              <div className="flex flex-col gap-3 lg:flex-row lg:items-center">
                <button
                  type="button"
                  onClick={() => handleRecordingStart()}
                  disabled={ACTIVE_PHASES.has(phase)}
                  className="vp-btn-primary min-h-[52px] w-full lg:flex-1 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {liveCopy.start}
                </button>
                <div className="rounded-full border border-vp-border/80 px-3 py-2 font-mono text-sm text-vp-text lg:shrink-0">
                  {phase === "recording" ? formatRecordingTime(recordingMs) : "--:--"}
                </div>
                <button
                  type="button"
                  onClick={() => requestRecordingStop()}
                  disabled={phase !== "recording" && !startPendingRef.current}
                  className="vp-btn-secondary min-h-[52px] w-full lg:flex-1 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {liveCopy.stop}
                </button>
              </div>

              {lastPipelineMessage ? (
                <p className={`text-sm ${phase === "error" ? "text-vp-warning" : "text-vp-muted"}`}>
                  {lastPipelineMessage}
                </p>
              ) : null}
            </div>

            <div className="vp-card flex min-h-[184px] flex-col p-5">
              <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
                {liveCopy.lastTranscript}
              </p>
              <div className="mt-4 flex-1 rounded-[20px] border border-vp-border/70 bg-vp-bg/65 p-4">
                <p className="whitespace-pre-wrap text-sm leading-7 text-vp-text/90">
                  {lastTranscript || liveCopy.noTranscript}
                </p>
              </div>
            </div>
          </div>
        </Section>
      </div>
    </div>
  );
}

export default Settings;
