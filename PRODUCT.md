# Product

<!-- impeccable:product-schema 1 -->

> Scritto il 29/11/2026 senza intervista: chi usa l'app ha chiesto di procedere in
> autonomia. I fatti vengono dal codice, dal log d'uso e da quanto è stato detto
> lavorando all'app. Dove c'è scritto "dedotto", nessuno l'ha confermato a voce.

## Platform

web

L'interfaccia è HTML e CSS dentro le finestre di un'app Tauri per macOS. Non è
un sito: gira su un Mac solo, in una finestra da 1120 per 760 punti che non
scende sotto 980 per 680, più una finestra flottante minuscola (la pill).

## Users

Chi scrive molto e preferisce dirlo: oggi Matteo, che detta quasi tutto quello
che scrive al computer (messaggi, istruzioni a strumenti di sviluppo, note), e
Massimiliano, autore della versione originale per Windows. In quattro mesi 3.566
dettature, con una mediana di undici secondi e il 16% oltre i ventisei.

Mentre detta, l'utente guarda un'altra applicazione, non questa. La finestra
delle impostazioni la apre di rado e con uno scopo preciso: sistemare una
chiave, aggiungere un nome che il modello sbaglia, ritrovare una frase dettata
prima, capire perché qualcosa non ha funzionato.

Dedotto: non ci sono oggi altri utenti, e non c'è un piano di distribuzione
pubblica.

## Product Purpose

Tieni premuto fn, parli, rilasci: il testo compare dove sta il cursore, in
qualunque applicazione. Riesce quando chi lo usa smette di pensarci: il testo è
quello detto, arriva subito, e niente di ciò che è stato detto va perso.

## Positioning

- L'audio parte mentre si parla, quindi l'attesa dopo il rilascio resta di circa
  due decimi di secondo a qualunque durata.
- Quello che dici arriva come lo hai detto: nessun modello riscrive il testo.
- Una dettatura non si butta mai: l'audio resta finché il testo non è inserito.

## Operating Context

- App della barra dei menu, senza icona nel Dock. Si avvia all'accesso.
- La pill sta sempre a schermo, piccola: dice se l'app è pronta, mostra la voce
  mentre si registra e le ultime parole riconosciute, dice cosa è andato storto
  e come rimediare, e a riposo ricorda se c'è una dettatura da recuperare. Sta
  sopra tutte le applicazioni e non ruba clic a quello che ha sotto.
- Tre permessi di macOS, facili da confondere: Monitoraggio input (per vedere
  fn), Accessibilità (per incollare), Microfono.
- Scorciatoie: fn tenuto premuto per dettare; Ctrl+Cmd+V per riavere l'ultima
  dettatura, incollandola di nuovo o ritrascrivendola se non era mai arrivata.
- Due motori: ElevenLabs Scribe in tempo reale (predefinito) e Groq Whisper.

## Capabilities and Constraints

Funziona davvero, oggi, su Mac:

- scelta del motore, chiavi API con prova di connessione;
- lingua della trascrizione, modello Whisper (solo per Groq);
- termini da riconoscere, con suggerimenti presi dalla cronologia;
- togliere le esitazioni, mostrare il testo nella pill mentre si parla;
- avvio all'accesso, mostrare o nascondere la pill (dal menu della barra);
- spostare la pill trascinandola; aprire la finestra con un doppio clic sulla
  pill, e con un clic solo quando ha il pallino rosa;
- cronologia locale con ricerca, preferiti, eliminazione;
- stato dei tre permessi, con i collegamenti alle Impostazioni di Sistema;
- lingua dell'interfaccia, italiano o inglese.

Tolto dall'interfaccia con la 0.4.0 (29/11/2026), perché su Mac non aveva
effetto:

- registrare scorciatoie di avvio e stop e i gesti alternativi (Ctrl+Alt e
  simili): il lato nativo riconosce solo fn, e la finestra lo dice;
- scegliere il microfono: il lato nativo usa quello predefinito del sistema, e
  la finestra mostra quale è;
- il riquadro "Debug" con l'ultimo testo, che non riceveva mai niente.

Il pulsante "Copia" della cronologia chiamava un comando che non esisteva: ora
il comando c'è e la copia funziona.

Vincoli: il lato nativo possiede la dettatura, l'interfaccia è solo un
visualizzatore e un pannello di configurazione. La pill non deve mai prendere il
fuoco né intercettare clic fuori da sé. Niente rete per disegnare l'interfaccia:
un'app che detta deve aprire le impostazioni anche senza connessione.

## Brand Commitments

- Nome: Therminal Voice. Fa parte della famiglia Therminal di Massimiliano.
- Logo esistente (`logo-tv.png`): un microfono verde acqua e una rete color
  rame. È di Massimiliano e non si ridisegna.
- Voce: italiano diretto, frasi corte, nessun gergo tecnico verso chi usa
  l'app. I messaggi dicono cosa è successo e cosa fare.
- Dedotto dalle richieste di luglio: la pill deve essere "fluida, elegante e
  minimale", sul modello di Wispr Flow, e sovrapporsi a tutto.
- Dedotto dalle preferenze espresse su altri lavori: niente che sembri generato
  in serie, e niente di vistoso.

## Evidence on Hand

- Log d'uso di quattro mesi, letto da `tools/rapporto-uso.py`.
- Misure in `docs/TEMPO-REALE.md` e `docs/AFFIDABILITA.md`.
- Nessuna fotografia, nessuna testimonianza, nessun dato di terzi: non vanno
  inventati.

## Product Principles

1. L'app migliore è quella che non si nota: ogni cosa che chiede attenzione deve
   guadagnarsela.
2. Niente controlli finti. Se una cosa non funziona non si mostra, e se non può
   funzionare lo si dice.
3. Lo stato si legge a colpo d'occhio: pronta, in ascolto, al lavoro, fatto,
   qualcosa non va, e in quest'ultimo caso cosa fare.
4. Quello che è stato detto è dell'utente: non si riscrive, non si perde, si
   ritrova.
5. Le soglie e le regole si decidono sui dati d'uso, e i dati si possono
   rileggere.

## Accessibility & Inclusion

Tutta la finestra delle impostazioni si usa da tastiera, con il fuoco sempre
visibile. Il colore non è mai l'unico portatore di uno stato: accanto c'è una
parola. Le animazioni rispettano la preferenza di sistema per il movimento
ridotto.
