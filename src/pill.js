// La pill: un visualizzatore, niente di piu.
//
// Non decide niente, non tiene tempo, non conosce la macchina a stati. Riceve
// fotogrammi dal coordinatore in Rust e li disegna. Se questo documento si
// ferma, si ferma un'animazione: la dettatura continua, perche vive altrove.
// Era esattamente il contrario prima, ed e la ragione per cui l'app sembrava
// rotta a caso.

import { listen } from "@tauri-apps/api/event";

const BAR_COUNT = 5;

const body = document.body;
const bars = Array.from(document.querySelectorAll("#bars .bar"));
const timerEl = document.getElementById("timer");
const labelEl = document.getElementById("label");
const barsEl = document.getElementById("bars");

/// Ogni barra tiene la propria altezza smorzata. Disegnare il livello grezzo
/// darebbe una forma d'onda che sfarfalla: la voce ha micro pause continue che
/// l'occhio legge come un guasto.
const smoothed = new Array(BAR_COUNT).fill(0);

/// Salita rapida e discesa lenta: la forma d'onda deve scattare sulla sillaba e
/// scendere con calma, altrimenti sembra scollegata da quello che si sta dicendo.
const RISE = 0.5;
const FALL = 0.16;

/// Ogni barra reagisce un po' diversamente, cosi le cinque non si muovono come
/// un blocco unico. I pesi sono fissi e simmetrici: al centro le piu alte.
const WEIGHTS = [0.55, 0.85, 1, 0.85, 0.55];

const MIN_HEIGHT = 3;
const MAX_HEIGHT = 18;

/// Livello a cui la forma d'onda tocca il massimo. Una voce vicina al microfono
/// ci arriva, una conversazione normale sta a poco meno.
const FULL_SCALE = 0.07;

let level = 0;
let frame = null;

function formatElapsed(ms) {
  const total = Math.floor(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

function draw() {
  for (let i = 0; i < BAR_COUNT; i += 1) {
    // Il livello e una media quadratica: il parlato normale al microfono sta
    // fra 0,01 e 0,08, non fra 0 e 1. Mappato senza correzione la forma d'onda
    // resta piatta e sembra che l'app non stia sentendo niente, che e la cosa
    // peggiore che possa comunicare mentre uno parla. Il riferimento e la
    // stessa soglia usata dal rilevamento del parlato.
    const normalizzato = Math.min(1, Math.sqrt(level / FULL_SCALE));
    const target = normalizzato * WEIGHTS[i];
    const rate = target > smoothed[i] ? RISE : FALL;
    smoothed[i] += (target - smoothed[i]) * rate;

    const height = MIN_HEIGHT + smoothed[i] * (MAX_HEIGHT - MIN_HEIGHT);
    bars[i].style.height = `${height.toFixed(1)}px`;
  }

  frame = requestAnimationFrame(draw);
}

function startDrawing() {
  if (frame === null) {
    frame = requestAnimationFrame(draw);
  }
}

function stopDrawing() {
  if (frame !== null) {
    cancelAnimationFrame(frame);
    frame = null;
  }

  // Azzera, cosi la dettatura successiva non parte dalle altezze della
  // precedente.
  smoothed.fill(0);
  for (const bar of bars) {
    bar.style.height = `${MIN_HEIGHT}px`;
  }
}

function render(state) {
  const phase = state?.phase ?? "idle";
  body.dataset.phase = phase;

  if (phase === "recording") {
    level = typeof state.level === "number" ? state.level : 0;
    barsEl.classList.remove("hidden");
    labelEl.classList.add("hidden");
    timerEl.classList.remove("hidden");
    timerEl.textContent = formatElapsed(state.elapsedMs ?? 0);
    startDrawing();
    return;
  }

  stopDrawing();

  if (phase === "working") {
    barsEl.classList.remove("hidden");
    timerEl.classList.add("hidden");
    labelEl.classList.add("hidden");
    return;
  }

  if (phase === "error") {
    barsEl.classList.add("hidden");
    timerEl.classList.add("hidden");
    labelEl.classList.remove("hidden");
    labelEl.textContent = state.message || "Qualcosa non ha funzionato.";
    return;
  }

  if (phase === "done") {
    barsEl.classList.add("hidden");
    timerEl.classList.add("hidden");
    labelEl.classList.remove("hidden");
    labelEl.textContent = "Fatto";
    return;
  }

  // A riposo: la finestra viene nascosta dal lato nativo, qui si azzera e basta.
  barsEl.classList.add("hidden");
  timerEl.classList.add("hidden");
  labelEl.classList.add("hidden");
}

listen("pill-state", (event) => render(event.payload));
