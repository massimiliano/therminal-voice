import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";
import { logDebug } from "./lib/debugLog";

/// Un errore in questa finestra la lascia completamente nera.
///
/// Non e un modo di dire: React smonta l'albero quando un render fallisce, e
/// quello che resta e il fondo scuro dell'app senza niente sopra. Da fuori
/// sembra una finestra che non ha finito di caricare, e non c'e nessun indizio
/// su cosa sia andato storto, perche una build di produzione non ha gli
/// strumenti di sviluppo. L'errore va quindi scritto dove si puo leggere, cioe
/// nello stesso log del backend.
function segnalaGuasto(origine, errore) {
  const dettaglio = errore?.stack || errore?.message || String(errore);
  logDebug(`ERRORE UI (${origine}): ${dettaglio}`);
}

window.addEventListener("error", (event) => {
  segnalaGuasto("eccezione", event.error ?? event.message);
});

window.addEventListener("unhandledrejection", (event) => {
  segnalaGuasto("promessa non gestita", event.reason);
});

/// Mostra qualcosa invece del nero.
///
/// Una finestra nera non dice niente e non offre nessuna via d'uscita. Anche
/// solo il messaggio dell'errore trasforma "e rotta" in qualcosa che si puo
/// riferire, e il pulsante evita di dover chiudere e riaprire l'app a mano.
class Recinto extends React.Component {
  constructor(props) {
    super(props);
    this.state = { errore: null };
  }

  static getDerivedStateFromError(errore) {
    return { errore };
  }

  componentDidCatch(errore, info) {
    segnalaGuasto("render", errore);
    logDebug(`ERRORE UI componente: ${info?.componentStack ?? "ignoto"}`);
  }

  render() {
    if (!this.state.errore) {
      return this.props.children;
    }

    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-4 p-10 text-center">
        <p className="text-lg font-semibold text-vp-text">
          Il pannello non si è aperto
        </p>
        <p className="max-w-lg text-sm leading-6 text-vp-muted">
          La dettatura continua a funzionare: questa è solo la finestra delle
          impostazioni. L&apos;errore è stato scritto nel log.
        </p>
        <code className="max-w-lg overflow-auto rounded-[12px] bg-vp-bg/60 p-3 text-left text-xs text-vp-muted">
          {this.state.errore?.message || String(this.state.errore)}
        </code>
        <button
          type="button"
          className="vp-btn"
          onClick={() => window.location.reload()}
        >
          Riprova
        </button>
      </div>
    );
  }
}

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    <Recinto>
      <App />
    </Recinto>
  </React.StrictMode>,
);
