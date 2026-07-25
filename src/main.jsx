import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import App from "./App";
import { BUBBLE_WINDOW_LABEL } from "./lib/bubble";
import "./index.css";

// La pill e le impostazioni condividono lo stesso documento ma non lo stesso sfondo:
// senza questo segno la finestra della pill eredita il fondo scuro dell'app e appare
// come un rettangolo opaco attorno alla pill invece che come un elemento fluttuante.
// Va messo prima del primo render, altrimenti si vede lo sfondo per un istante.
function markBubbleSurface() {
  if (typeof window === "undefined") {
    return;
  }

  // L'etichetta della finestra e l'unico segnale affidabile: il percorso dipende da
  // come Tauri serve la pagina e non coincide con l'url richiesto.
  let isBubble = window.location.pathname.includes(BUBBLE_WINDOW_LABEL);

  try {
    isBubble = getCurrentWebviewWindow().label === BUBBLE_WINDOW_LABEL;
  } catch {
    // Fuori da Tauri resta valida la sola lettura del percorso.
  }

  if (isBubble) {
    document.documentElement.dataset.surface = "bubble";
  }
}

markBubbleSurface();

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
