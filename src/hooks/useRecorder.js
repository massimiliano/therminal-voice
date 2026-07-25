import { useCallback, useEffect, useRef, useState } from "react";
import { translate } from "../i18n/useI18n";
import { resolveRecordingMimeType } from "../lib/audioFormat";
import { logDebug } from "../lib/debugLog";
import { IS_MAC } from "../lib/platform";
import { useSettingsStore } from "../stores/settingsStore";
import { useNativeRecorder } from "./useNativeRecorder";

/// Su macOS la registrazione passa dal backend nativo, altrove da MediaRecorder.
/// La scelta e fissa per piattaforma, quindi l'ordine degli hook resta stabile.
export function useRecorder(deviceId = "") {
  const nativeRecorder = useNativeRecorder();
  const webRecorder = useWebRecorder(deviceId);

  return IS_MAC ? nativeRecorder : webRecorder;
}

function useWebRecorder(deviceId = "") {
  const uiLanguage = useSettingsStore((state) => state.uiLanguage);
  const [isRecording, setIsRecording] = useState(false);
  const [audioLevel, setAudioLevel] = useState(0);
  const mediaRecorderRef = useRef(null);
  const chunksRef = useRef([]);
  const streamRef = useRef(null);
  const audioContextRef = useRef(null);
  const analyserRef = useRef(null);
  const sourceRef = useRef(null);
  const levelFrameRef = useRef(null);
  const levelBufferRef = useRef(null);

  const stopLevelMeter = useCallback(() => {
    if (levelFrameRef.current) {
      window.cancelAnimationFrame(levelFrameRef.current);
      levelFrameRef.current = null;
    }

    sourceRef.current?.disconnect?.();
    sourceRef.current = null;
    analyserRef.current = null;
    levelBufferRef.current = null;

    if (audioContextRef.current) {
      audioContextRef.current.close().catch(() => null);
      audioContextRef.current = null;
    }

    setAudioLevel(0);
  }, []);

  const stopTracks = useCallback(() => {
    stopLevelMeter();
    streamRef.current?.getTracks().forEach((track) => track.stop());
    streamRef.current = null;
  }, [stopLevelMeter]);

  const startLevelMeter = useCallback(async (stream) => {
    const AudioContextCtor = window.AudioContext || window.webkitAudioContext;

    if (!AudioContextCtor) {
      logDebug("AudioContext unavailable, waveform disabled");
      setAudioLevel(0);
      return;
    }

    const context = new AudioContextCtor();
    const analyser = context.createAnalyser();
    const source = context.createMediaStreamSource(stream);

    analyser.fftSize = 256;
    analyser.smoothingTimeConstant = 0.82;
    source.connect(analyser);

    const buffer = new Uint8Array(analyser.fftSize);

    audioContextRef.current = context;
    analyserRef.current = analyser;
    sourceRef.current = source;
    levelBufferRef.current = buffer;

    const updateLevel = () => {
      if (!analyserRef.current || !levelBufferRef.current) {
        return;
      }

      analyserRef.current.getByteTimeDomainData(levelBufferRef.current);

      let sum = 0;
      for (const value of levelBufferRef.current) {
        const normalized = (value - 128) / 128;
        sum += normalized * normalized;
      }

      const rms = Math.sqrt(sum / levelBufferRef.current.length);
      setAudioLevel((current) => Math.max(rms, current * 0.55));
      levelFrameRef.current = window.requestAnimationFrame(updateLevel);
    };

    if (context.state === "suspended") {
      await context.resume().catch(() => null);
    }

    updateLevel();
  }, []);

  const start = useCallback(async () => {
    if (isRecording) {
      logDebug("Recorder start ignored because already recording");
      return;
    }

    // Whisper lavora a 16 kHz mono: registrare in stereo ad alta frequenza significa
    // solo caricare piu byte per poi buttarli. Misurato sullo stesso campione, la
    // trascrizione e identica e il giro di rete si dimezza.
    const audioConstraints = {
      channelCount: { ideal: 1 },
      sampleRate: { ideal: 16000 },
      echoCancellation: { ideal: true },
      noiseSuppression: { ideal: true },
      autoGainControl: { ideal: true },
      ...(deviceId ? { deviceId: { exact: deviceId } } : {}),
    };

    let stream;

    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: audioConstraints });
      logDebug("getUserMedia succeeded with requested constraints");
    } catch (error) {
      if (deviceId) {
        logDebug("getUserMedia with explicit device failed, retrying with default audio input");
        stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      } else {
        logDebug(`getUserMedia failed: ${error?.message || String(error)}`);
        throw error;
      }
    }

    const mimeType = resolveRecordingMimeType();
    const recorder = new MediaRecorder(stream, {
      ...(mimeType ? { mimeType } : {}),
      // 48 kbps in Opus mono bastano al parlato. Verificato sullo stesso campione:
      // testo trascritto identico a 128 kbps, con il caricamento dimezzato.
      audioBitsPerSecond: 48000,
    });
    logDebug(`MediaRecorder formato=${recorder.mimeType || "predefinito"}`);

    chunksRef.current = [];
    streamRef.current = stream;
    mediaRecorderRef.current = recorder;
    await startLevelMeter(stream);

    recorder.ondataavailable = (event) => {
      if (event.data?.size) {
        chunksRef.current.push(event.data);
      }
    };

    recorder.start();
    setIsRecording(true);
    logDebug("MediaRecorder started");
  }, [deviceId, isRecording, startLevelMeter]);

  const stop = useCallback(() => {
    return new Promise((resolve, reject) => {
      const recorder = mediaRecorderRef.current;

      if (!recorder) {
        setAudioLevel(0);
        logDebug("Recorder stop requested without active MediaRecorder");
        resolve(new Blob([], { type: "audio/webm" }));
        return;
      }

      recorder.onstop = () => {
        const blob = new Blob(chunksRef.current, {
          type: recorder.mimeType || "audio/webm",
        });

        mediaRecorderRef.current = null;
        setIsRecording(false);
        stopTracks();
        logDebug("MediaRecorder stopped successfully");
        resolve(blob);
      };

      recorder.onerror = (event) => {
        mediaRecorderRef.current = null;
        setIsRecording(false);
        stopTracks();
        logDebug(`MediaRecorder error: ${event.error?.message || String(event.error)}`);
        reject(event.error || new Error(translate(uiLanguage, "errors.recordingFailed")));
      };

      recorder.stop();
    });
  }, [stopTracks, uiLanguage]);

  useEffect(() => stopTracks, [stopTracks]);

  return {
    isRecording,
    audioLevel,
    start,
    stop,
  };
}
