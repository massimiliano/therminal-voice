import { useEffect } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import LoadingScreen from "./components/LoadingScreen";
import RecorderBubble from "./components/RecorderBubble";
import Settings from "./components/Settings";
import { BUBBLE_WINDOW_LABEL } from "./lib/bubble";
import { logDebug } from "./lib/debugLog";
import { useSettingsStore } from "./stores/settingsStore";
import { useStatsStore } from "./stores/statsStore";

function SettingsRuntime() {
  const initializeSettings = useSettingsStore((state) => state.initialize);
  const initializeStats = useStatsStore((state) => state.initialize);
  const settingsHydrated = useSettingsStore((state) => state.hydrated);
  const statsHydrated = useStatsStore((state) => state.hydrated);

  useEffect(() => {
    logDebug("App initialize requested");
    initializeSettings();
    initializeStats();
  }, [initializeSettings, initializeStats]);
  const isReady = settingsHydrated && statsHydrated;

  useEffect(() => {
    logDebug(`App settings-only runtime isReady=${String(isReady)}`);
  }, [isReady]);

  useEffect(() => {
    document.body.style.overflow = "auto";
    document.body.style.userSelect = "auto";
    document.documentElement.style.overflow = "auto";
    document.documentElement.style.background = "";
    document.documentElement.style.backgroundImage = "";
    document.body.style.background = "";
    document.body.style.backgroundImage = "";

    return () => {
      document.body.style.overflow = "";
      document.body.style.userSelect = "";
      document.documentElement.style.overflow = "";
      document.documentElement.style.background = "";
      document.documentElement.style.backgroundImage = "";
      document.body.style.background = "";
      document.body.style.backgroundImage = "";
    };
  }, []);

  if (!isReady) {
    return <LoadingScreen />;
  }

  return <Settings />;
}

function App() {
  if (typeof window !== "undefined") {
    try {
      if (getCurrentWebviewWindow().label === BUBBLE_WINDOW_LABEL) {
        return <RecorderBubble />;
      }
    } catch {
      if (window.location.pathname === "/bubble") {
        return <RecorderBubble />;
      }
    }
  }

  return <SettingsRuntime />;
}

export default App;
