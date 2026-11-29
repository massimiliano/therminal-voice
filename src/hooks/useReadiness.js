import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getPermissions } from "../lib/app";
import { resolveEngine } from "../lib/constants";
import { logDebug } from "../lib/debugLog";
import { useSettingsStore } from "../stores/settingsStore";

/// L'app puo dettare, adesso? E se no, cosa manca e in quale vista si sistema.
///
/// E la stessa domanda a cui risponde la pill con il suo pallino, ma qui c'e
/// spazio per dire anche il perche. La fase arriva dal coordinatore: questa
/// finestra non decide niente, mostra.
export function useReadiness() {
  const settings = useSettingsStore((state) => state);
  const [permissions, setPermissions] = useState(null);
  const [phase, setPhase] = useState("idle");

  useEffect(() => {
    let active = true;

    const refresh = async () => {
      try {
        const next = await getPermissions();
        if (active) {
          setPermissions(next);
        }
      } catch (error) {
        logDebug(`Lettura permessi fallita: ${error?.message || String(error)}`);
      }
    };

    refresh();

    // I permessi si concedono in un'altra applicazione: senza rileggerli la
    // finestra resterebbe indietro, e sembrerebbe che non sia successo niente.
    const timer = window.setInterval(refresh, 2000);

    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    let unlisten;
    let disposed = false;

    listen("pill-state", (event) => {
      setPhase(event.payload?.phase ?? "idle");
    })
      .then((cleanup) => {
        if (disposed) {
          cleanup();
        } else {
          unlisten = cleanup;
        }
      })
      .catch((error) => {
        logDebug(`Ascolto dello stato non riuscito: ${error?.message || String(error)}`);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return useMemo(() => {
    const engine = resolveEngine(settings);
    const key = engine === "elevenlabs" ? settings.elevenLabsApiKey : settings.apiKey;
    const issues = [];

    if (!(key ?? "").trim()) {
      issues.push({ kind: "key", engine, view: "engine" });
    }

    if (permissions) {
      for (const name of ["inputMonitoring", "accessibility", "microphone"]) {
        if (permissions[name] !== "granted") {
          issues.push({ kind: name, view: "general" });
        }
      }

      const granted =
        permissions.inputMonitoring === "granted" && permissions.accessibility === "granted";

      if (granted && !permissions.keyListenerRunning) {
        issues.push({ kind: "listener", view: "general" });
      }
    }

    const state = issues.length
      ? "attention"
      : phase === "recording"
        ? "recording"
        : phase === "working"
          ? "working"
          : "ready";

    return { state, issues, permissions, engine };
  }, [permissions, phase, settings]);
}
