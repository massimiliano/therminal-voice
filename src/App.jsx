import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import logoMark from "./assets/logo-tv-piccolo.png";
import {
  IconEngine,
  IconGeneral,
  IconRoll,
  IconStats,
  IconWords,
} from "./components/icons";
import { useReadiness } from "./hooks/useReadiness";
import { useI18n } from "./i18n/useI18n";
import { logDebug } from "./lib/debugLog";
import { useHistoryStore } from "./stores/historyStore";
import { useSettingsStore } from "./stores/settingsStore";
import { useStatsStore } from "./stores/statsStore";
import Cronologia from "./views/Cronologia";
import Generale from "./views/Generale";
import Motore from "./views/Motore";
import Parole from "./views/Parole";
import Statistiche from "./views/Statistiche";

// Questo documento serve solo alle impostazioni. La pill ha il suo, servito da
// pill.html: condividerlo significava caricare l'intero bundle React dentro una
// finestra sempre viva.

const VIEWS = [
  { id: "history", Icon: IconRoll, Component: Cronologia },
  { id: "words", Icon: IconWords, Component: Parole },
  { id: "engine", Icon: IconEngine, Component: Motore },
  { id: "general", Icon: IconGeneral, Component: Generale },
  { id: "stats", Icon: IconStats, Component: Statistiche },
];

/// La fascia che compare solo quando l'app non puo dettare: dice cosa manca,
/// cosa comporta, e porta nel punto in cui si sistema.
function Attention({ issue, go, view, t }) {
  const elsewhere = issue.view !== view;

  return (
    <div className="tv-attention" role="alert">
      <p>
        <strong>{t("attention.title")}</strong>{" "}
        {t(`attention.${issue.kind}`, { engine: t(`engine.engineName.${issue.engine ?? "elevenlabs"}`) })}
      </p>
      {elsewhere ? (
        <button type="button" className="tv-btn" onClick={() => go(issue.view)}>
          {t(`attention.open.${issue.view}`)}
        </button>
      ) : null}
    </div>
  );
}

function App() {
  const { t } = useI18n();
  const initializeSettings = useSettingsStore((state) => state.initialize);
  const settingsHydrated = useSettingsStore((state) => state.hydrated);
  const initializeStats = useStatsStore((state) => state.initialize);
  const reloadStats = useStatsStore((state) => state.reload);
  const loadHistory = useHistoryStore((state) => state.load);

  const [view, setView] = useState("history");
  const [version, setVersion] = useState("");
  const readiness = useReadiness();

  useEffect(() => {
    initializeSettings();
    initializeStats().catch(() => null);
    loadHistory();
    getVersion()
      .then(setVersion)
      .catch(() => null);
  }, [initializeSettings, initializeStats, loadHistory]);

  useEffect(() => {
    logDebug(`Impostazioni pronte: ${String(settingsHydrated)}`);
  }, [settingsHydrated]);

  // Chiudere la finestra la nasconde: l'app vive nella barra dei menu, e la
  // dettatura non deve fermarsi perche si e chiuso un pannello.
  useEffect(() => {
    let unlisten;
    let disposed = false;
    const appWindow = getCurrentWindow();

    appWindow
      .onCloseRequested(async (event) => {
        event.preventDefault();
        await appWindow.hide();
      })
      .then((cleanup) => {
        if (disposed) {
          cleanup();
        } else {
          unlisten = cleanup;
        }
      })
      .catch((error) => {
        logDebug(`Chiusura della finestra non agganciata: ${error?.message || String(error)}`);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Una dettatura finita mentre la finestra e aperta compare subito, e le
  // statistiche la contano.
  useEffect(() => {
    const cleanups = [];
    let disposed = false;

    const bind = async (name, handler) => {
      const cleanup = await listen(name, handler);
      if (disposed) {
        cleanup();
      } else {
        cleanups.push(cleanup);
      }
    };

    bind("history-updated", () => loadHistory()).catch(() => null);
    bind("stats-updated", () => reloadStats().catch(() => null)).catch(() => null);

    return () => {
      disposed = true;
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [loadHistory, reloadStats]);

  if (!settingsHydrated) {
    return (
      <div className="tv-loading" role="status">
        {t("common.loading")}
      </div>
    );
  }

  const current = VIEWS.find((item) => item.id === view) ?? VIEWS[0];
  const View = current.Component;
  const issue = readiness.issues[0];
  const flagged = new Set(readiness.issues.map((item) => item.view));

  return (
    <div className="tv-app">
      <aside className="tv-rail">
        <div className="tv-brand">
          <img src={logoMark} alt="" />
          <span className="tv-brand-name">Therminal Voice</span>
        </div>

        <nav aria-label={t("nav.label")}>
          <ul className="tv-nav">
            {VIEWS.map(({ id, Icon }) => (
              <li key={id}>
                <button
                  type="button"
                  className="tv-nav-item"
                  aria-current={id === current.id ? "page" : undefined}
                  onClick={() => setView(id)}
                >
                  <Icon />
                  {t(`nav.${id}`)}
                  {flagged.has(id) ? (
                    <>
                      <span className="tv-nav-flag" aria-hidden="true" />
                      <span className="tv-visually-hidden">{t("attention.flag")}</span>
                    </>
                  ) : null}
                </button>
              </li>
            ))}
          </ul>
        </nav>

        <div className="tv-rail-foot">
          <div className="tv-state" data-state={readiness.state} role="status">
            <span className="tv-state-mark" aria-hidden="true" />
            {t(`state.${readiness.state}`)}
          </div>
          <p className="tv-state-detail">
            {issue
              ? t(`state.detail.${issue.kind}`)
              : t(`state.detail.${readiness.state}`)}
          </p>
          {version ? <p className="tv-version">{version}</p> : null}
        </div>
      </aside>

      <main className="tv-view">
        {issue ? <Attention issue={issue} go={setView} view={current.id} t={t} /> : null}
        <View readiness={readiness} go={setView} />
      </main>
    </div>
  );
}

export default App;
