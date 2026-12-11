// La pill: un visualizzatore, niente di più.
//
// Non decide niente, non tiene tempo, non conosce la macchina a stati. Riceve
// fotogrammi dal coordinatore in Rust e li disegna. Se questo documento si
// ferma, si ferma un'animazione: la dettatura continua, perché vive altrove.
// Era esattamente il contrario prima, ed è la ragione per cui l'app sembrava
// rotta a caso.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const body = document.body;
const pill = document.getElementById("pill");
const barre = Array.from(document.querySelectorAll("#onda .barra"));
const tempoEl = document.getElementById("tempo");
const paroleEl = document.getElementById("parole-testo");
const messaggioEl = document.getElementById("messaggio");
const azioneEl = document.getElementById("azione");

const CENTRO = (barre.length - 1) / 2;

/// La barra al centro è la voce di adesso; ogni passo verso l'esterno è la
/// voce di un attimo prima. Così le barre non si muovono in blocco e non
/// inventano niente: una sillaba nasce al centro e si allarga verso i bordi.
const RITARDO_MS = 46;

/// Verso i bordi le barre sono più basse, come la coda di un'onda.
const PESI = barre.map((_, i) => 1 - 0.16 * Math.abs(i - CENTRO));

/// Salita rapida e discesa lenta: la forma d'onda deve scattare sulla sillaba
/// e scendere con calma, altrimenti sembra scollegata da quello che si dice.
const SALITA = 0.55;
const DISCESA = 0.2;

const ALTEZZA_MINIMA = 2;
const ALTEZZA_MASSIMA = 16;

/// Livello a cui la forma d'onda tocca il massimo. Una voce vicina al microfono
/// ci arriva, una conversazione normale sta a poco meno.
const FONDO_SCALA = 0.07;

/// Sotto questo livello c'è solo il rumore della stanza: le barre restano
/// puntini, così il silenzio si distingue dalla voce a colpo d'occhio.
const RUMORE = 0.003;

/// Quanta storia serve: il ritardo della barra più esterna, con un margine.
const STORIA_MS = RITARDO_MS * (CENTRO + 2);

let livello = 0;
let seguito = 0;
let fotogramma = null;
/// Coppie [istante, valore], dalla più vecchia alla più recente.
const storia = [];

function tempoTrascorso(ms) {
  const totale = Math.floor(ms / 1000);
  return `${Math.floor(totale / 60)}:${String(totale % 60).padStart(2, "0")}`;
}

/// Il valore che la voce aveva `fa` millisecondi fa.
function valoreDi(ora, fa) {
  const quando = ora - fa;

  for (let i = storia.length - 1; i >= 0; i -= 1) {
    if (storia[i][0] <= quando) {
      return storia[i][1];
    }
  }

  return storia.length ? storia[0][1] : 0;
}

function disegna(ora) {
  // Il livello è una media quadratica: il parlato normale sta fra 0,01 e 0,08,
  // non fra 0 e 1. Senza correzione la forma d'onda resta piatta e sembra che
  // l'app non stia sentendo niente, che è la cosa peggiore che possa
  // comunicare mentre uno parla.
  const bersaglio = Math.min(1, Math.sqrt(Math.max(0, livello - RUMORE) / FONDO_SCALA));
  seguito += (bersaglio - seguito) * (bersaglio > seguito ? SALITA : DISCESA);

  storia.push([ora, seguito]);
  while (storia.length > 2 && storia[1][0] < ora - STORIA_MS) {
    storia.shift();
  }

  for (let i = 0; i < barre.length; i += 1) {
    const valore = valoreDi(ora, Math.abs(i - CENTRO) * RITARDO_MS) * PESI[i];
    const altezza = ALTEZZA_MINIMA + valore * (ALTEZZA_MASSIMA - ALTEZZA_MINIMA);
    barre[i].style.height = `${altezza.toFixed(1)}px`;
  }

  fotogramma = requestAnimationFrame(disegna);
}

function avviaDisegno() {
  if (fotogramma === null) {
    fotogramma = requestAnimationFrame(disegna);
  }
}

function fermaDisegno() {
  if (fotogramma === null) {
    return;
  }

  cancelAnimationFrame(fotogramma);
  fotogramma = null;

  // Azzera, così la dettatura successiva non parte dalle altezze della
  // precedente. Togliere l'altezza scritta a mano restituisce le barre al CSS,
  // che le riporta a puntini con la sua transizione.
  seguito = 0;
  storia.length = 0;
  for (const barra of barre) {
    barra.style.height = "";
  }
}

/// Quanto può allargarsi lo spazio delle parole, in punti.
const PAROLE_MASSIMO = 270;
let larghezzaParole = 0;

/// Il nastro si srotola con le parole: largo quanto il testo detto finora, a
/// passi di otto punti per non tremare a ogni lettera. Durante una dettatura
/// cresce soltanto, perché il testo provvisorio ogni tanto si accorcia e un
/// nastro che rientra a metà frase è un movimento che non dice niente.
function allargaNastro() {
  const misura = Math.ceil(paroleEl.getBoundingClientRect().width / 8) * 8;
  const nuova = Math.min(PAROLE_MASSIMO, misura);

  if (nuova > larghezzaParole) {
    larghezzaParole = nuova;
    body.style.setProperty("--parole", `${nuova}px`);
  }
}

function chiudiNastro() {
  if (larghezzaParole !== 0) {
    larghezzaParole = 0;
    body.style.setProperty("--parole", "0px");
  }
}

/// Una riga per chi usa un lettore di schermo. Cambia con la fase, non a ogni
/// fotogramma.
function descrizione(stato, fase) {
  switch (fase) {
    case "recording":
      return "In ascolto";
    case "working":
      return "Trascrizione in corso";
    case "done":
      return "Fatto";
    case "error":
    case "note":
      return stato.action ? `${stato.message}. Control Command V: ${stato.action}` : stato.message;
    case "notReady":
      return "Non pronta: apri la finestra per vedere cosa manca";
    default:
      return stato.pending ? "Pronta. Control Command V recupera l'ultima dettatura" : "Pronta";
  }
}

let ultimaDescrizione = "";

/// Cosa mostrare, per fase. Quali pezzi siano visibili lo decide il CSS a
/// partire dagli attributi del body: qui si scrivono solo i valori che cambiano.
function render(stato) {
  const fase = stato?.phase ?? "idle";

  body.dataset.phase = fase;
  body.dataset.dir = stato?.reverse ? "rev" : "fwd";
  body.dataset.pending = fase === "idle" ? (stato?.pending ?? "") : "";

  const conRimedio = (fase === "error" || fase === "note") && Boolean(stato?.action);
  body.dataset.rimedio = conRimedio ? "1" : "0";

  const voce = descrizione(stato ?? {}, fase);
  if (voce !== ultimaDescrizione) {
    ultimaDescrizione = voce;
    pill.setAttribute("aria-label", `Therminal Voice: ${voce}`);
  }

  if (fase === "recording") {
    livello = typeof stato.level === "number" ? stato.level : 0;

    const tempo = tempoTrascorso(stato.elapsedMs ?? 0);
    if (tempoEl.textContent !== tempo) {
      tempoEl.textContent = tempo;
    }

    // Le ultime parole riconosciute, già tagliate dal lato nativo. Lo stato
    // arriva trenta volte al secondo e il testo cambia tre: si tocca il
    // documento solo quando c'è davvero qualcosa di diverso da scrivere.
    const parole = typeof stato.text === "string" ? stato.text : "";
    if (paroleEl.textContent !== parole) {
      paroleEl.textContent = parole;
      allargaNastro();
    }
    // Una volta aperto, lo spazio delle parole resta aperto fino alla fine: il
    // testo provvisorio si svuota a ogni conferma intermedia, e un nastro che
    // si chiude e si riapre a metà discorso è un movimento che non dice niente.
    if (parole) {
      body.dataset.parole = "1";
    }

    avviaDisegno();
    return;
  }

  body.dataset.parole = "0";
  chiudiNastro();

  // Fuori dalla registrazione le barre non seguono più niente di reale: fermare
  // il ciclo di disegno significa che a riposo la pill non consuma nulla, ed è
  // lo stato in cui passa quasi tutto il tempo.
  fermaDisegno();

  if (fase === "error" || fase === "note") {
    messaggioEl.textContent = stato.message || (fase === "error" ? "Qualcosa non ha funzionato" : "");
    azioneEl.textContent = stato.action || "";
  }

  // "idle", "notReady", "working" e "done" non hanno niente da scrivere: la
  // differenza è tutta nella testina, e la fa il CSS.
}

const ascolti = [
  listen("pill-state", (event) => {
    render(event.payload);
    // Finché non arriva il primo stato la capsula non si mostra: non si sa
    // ancora da che parte della tela debba stare, e farla comparire da una
    // parte per poi spostarla dall'altra è un salto che non dice niente.
    body.dataset.pronta = "1";
  }),
  // Il puntatore sopra la capsula. Lo dice il lato nativo: la finestra non è
  // mai quella attiva, e in una finestra non attiva la pagina non riceve i
  // movimenti del mouse.
  listen("pill-hover", (event) => {
    body.dataset.hover = event.payload ? "1" : "0";
  }),
];

/// Un clic senza trascinare. Decide il lato nativo cosa sia stato, perché il
/// trascinamento della finestra si mangia il rilascio del tasto e qui non
/// arriverebbe mai.
pill.addEventListener("mousedown", (event) => {
  if (event.button === 0) {
    invoke("pill_pressed").catch(() => {});
  }
});

// Lo stato pubblicato prima che questo documento fosse pronto è andato perso:
// lo si richiede, invece di sperare che ne arrivi un altro. Lo si richiede
// solo quando l'ascolto è davvero attivo: registrarlo richiede un giro fino al
// lato nativo, e una risposta arrivata prima andrebbe persa anche lei. La
// prova dal vivo l'ha trovata così: pill dal lato sbagliato della tela fino
// alla prima dettatura.
Promise.all(ascolti)
  .then(() => invoke("pill_ready"))
  .catch(() => {});

// Se lo stato non arriva lo stesso, la pill si mostra comunque: una pill al
// posto sbagliato si corregge alla prima dettatura, una pill che non si vede
// sembra un'app che non è partita.
setTimeout(() => {
  if (body.dataset.pronta !== "1") {
    invoke("pill_ready").catch(() => {});
    setTimeout(() => {
      body.dataset.pronta = "1";
    }, 600);
  }
}, 1200);
