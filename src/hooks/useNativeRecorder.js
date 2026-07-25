import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { logDebug } from "../lib/debugLog";

/// WAV a 16 kHz, mono, 16 bit: 32.000 byte al secondo, piu 44 byte di intestazione.
const WAV_BYTES_PER_SECOND = 32000;
const WAV_HEADER_BYTES = 44;
/// Ogni lettura del livello e una chiamata al backend: 60 ms danno una forma d'onda
/// fluida senza tempestare il canale IPC.
const LEVEL_POLL_MS = 60;

export function wavDurationMs(byteLength) {
  return Math.max(0, ((byteLength - WAV_HEADER_BYTES) / WAV_BYTES_PER_SECOND) * 1000);
}

/// Registratore che passa dal backend nativo invece che da MediaRecorder.
/// Su macOS e l'unica strada percorribile: WKWebView nega getUserMedia senza
/// mostrare alcun dialogo, e una finestra nascosta viene comunque rallentata.
export function useNativeRecorder() {
  const [isRecording, setIsRecording] = useState(false);
  const [audioLevel, setAudioLevel] = useState(0);
  const levelTimerRef = useRef(null);

  const stopLevelPolling = useCallback(() => {
    if (levelTimerRef.current) {
      window.clearInterval(levelTimerRef.current);
      levelTimerRef.current = null;
    }

    setAudioLevel(0);
  }, []);

  const startLevelPolling = useCallback(() => {
    stopLevelPolling();

    levelTimerRef.current = window.setInterval(() => {
      invoke("get_audio_level")
        .then((level) => {
          // La discesa lenta evita che le barre sbattano a zero fra una sillaba e
          // l'altra: la voce ha pause continue, la forma d'onda non deve seguirle tutte.
          setAudioLevel((current) => Math.max(Number(level) || 0, current * 0.6));
        })
        .catch(() => null);
    }, LEVEL_POLL_MS);
  }, [stopLevelPolling]);

  const start = useCallback(async () => {
    if (isRecording) {
      logDebug("Registrazione nativa ignorata: gia in corso");
      return;
    }

    await invoke("start_audio_capture");
    setIsRecording(true);
    startLevelPolling();
    logDebug("Registrazione nativa avviata");
  }, [isRecording, startLevelPolling]);

  const stop = useCallback(async () => {
    stopLevelPolling();
    setIsRecording(false);

    let wav;

    try {
      wav = await invoke("stop_audio_capture");
    } catch (error) {
      // Il backend segnala il silenzio con un codice, non con una frase: qui diventa
      // un messaggio che dice all'utente cosa e successo.
      if (String(error) === "SILENCE") {
        logDebug("Registrazione scartata: nessuna voce rilevata");
        throw new Error("SILENCE");
      }

      throw error;
    }
    const bytes = wav instanceof ArrayBuffer ? new Uint8Array(wav) : new Uint8Array(wav ?? []);
    logDebug(`Registrazione nativa chiusa: ${bytes.byteLength} byte`);

    return new Blob([bytes], { type: "audio/wav" });
  }, [stopLevelPolling]);

  useEffect(() => stopLevelPolling, [stopLevelPolling]);

  return { isRecording, audioLevel, start, stop };
}
