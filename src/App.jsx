import { useEffect } from "react";
import LoadingScreen from "./components/LoadingScreen";
import Settings from "./components/Settings";
import { logDebug } from "./lib/debugLog";
import { useSettingsStore } from "./stores/settingsStore";
import { useStatsStore } from "./stores/statsStore";

// Questo documento serve solo alle impostazioni. La pill ha il suo, servito da
// pill.html: condividerlo significava caricare l'intero bundle React dentro una
// finestra sempre viva, e portarsi dietro lo sfondo scuro dell'app da mascherare
// con un attributo sul documento.
function App() {
  const initializeSettings = useSettingsStore((state) => state.initialize);
  const initializeStats = useStatsStore((state) => state.initialize);
  const settingsHydrated = useSettingsStore((state) => state.hydrated);
  const statsHydrated = useStatsStore((state) => state.hydrated);

  useEffect(() => {
    initializeSettings();
    initializeStats();
  }, [initializeSettings, initializeStats]);

  const isReady = settingsHydrated && statsHydrated;

  useEffect(() => {
    logDebug(`Impostazioni pronte: ${String(isReady)}`);
  }, [isReady]);

  if (!isReady) {
    return <LoadingScreen />;
  }

  return <Settings />;
}

export default App;
