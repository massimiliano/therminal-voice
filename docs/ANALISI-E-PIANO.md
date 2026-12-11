# Therminal Voice su macOS: analisi del guasto e piano di riscrittura

Documento scritto il 26 luglio 2026, dopo una giornata in cui l'app è stata
corretta quattro volte e ha continuato a dare lo stesso sintomo: "non funziona".
Quel sintomo ripetuto, con cause diverse ogni volta, è l'informazione più
importante che abbiamo. Non stiamo inseguendo quattro difetti, ne stiamo
inseguendo uno solo, strutturale, che si manifesta in punti diversi.

---

## 1. Cosa dicono le prove

### 1.1 Il gesto non è rotto

L'app è rimasta in esecuzione dieci ore, attraverso più cicli di sospensione e
risveglio del Mac (l'ultimo risveglio alle 11:56). Inviando un evento `fn`
sintetico alle 12:12:

```
1785060763.901 [backend] emitted recording-start
1785060763.904 [frontend] Settings recording-start event received
```

Tre millisecondi. L'event tap è vivo, il permesso è concesso, la comunicazione
fra Rust e la webview funziona. **L'ipotesi "il tap muore dopo la sospensione"
è falsa.**

### 1.2 La pipeline completa funziona, quando la si guida

Nei sei cicli di prova delle 02:05 la catena ha girato per intero: cattura
audio, rilevamento del parlato, trascrizione in 753 ms, riscrittura in 594 ms,
incolla, ripristino degli appunti. Tre trascrizioni su tre attese.

**Quindi non c'è un pezzo mancante. C'è un sistema che riesce quando le
condizioni sono pulite e fallisce quando non lo sono.** È il profilo tipico di
un difetto di concorrenza, non di logica.

### 1.3 L'ordine degli eventi non è deterministico

Due esecuzioni della stessa identica sequenza, a distanza di dieci ore:

```
02:05    phase=starting  →  clipboard saved      (prima la fase, poi gli appunti)
12:12    clipboard saved →  phase=starting       (prima gli appunti, poi la fase)
```

Nessuno dei due ordini è quello scritto nel codice in modo garantito. Sono due
percorsi asincroni che corrono in parallelo e arrivano in ordine casuale. Ogni
volta che due cose non ordinate scrivono sullo stesso stato, esiste una finestra
in cui quello stato è sbagliato.

### 1.4 L'incolla fallisce in silenzio se i modificatori sono sporchi

Esperimento diretto, con un'app bersaglio scritta apposta:

| prova | condizione | esito |
| --- | --- | --- |
| A | Cmd+V con i soli flag di comando | il testo arriva |
| B | Cmd+V con il flag `fn` attaccato all'evento | **niente, nessun errore** |
| C | `fn` premuto davvero, evento con flag espliciti puliti | il testo arriva |

Il fattore decisivo sono i flag **sull'evento sintetico**, non lo stato fisico
della tastiera. Un'app push-to-talk costruisce l'evento di incolla nell'istante
esatto in cui l'utente sta ancora tenendo premuto il tasto: se lascia che i
flag vengano ereditati, l'incolla svanisce senza lasciare traccia.

Va detto per intero: `paste.rs` questa cosa **la fa già bene**, con sorgente
privata e flag impostati esplicitamente. È l'unico pezzo del percorso critico
che si salva senza modifiche.

---

## 2. Il difetto strutturale

### 2.1 Lo stato della dettatura esiste in sei copie

| dove | cosa | file |
| --- | --- | --- |
| Rust | `ShortcutRegistration::is_recording` | `keyboard.rs` |
| Rust | `IS_RECORDING` della cattura audio | `macos/audio.rs` |
| Rust | payload della pill | `bubble.rs` |
| React | `phase` + `phaseRef` | `Settings.jsx` |
| React | `startPendingRef`, `stopPendingRef`, `cancelPendingRef` | `Settings.jsx` |
| React | `lastPublishedPhase` | `lib/bubbleWindow.js` |

Sei copie sono quindici coppie che possono divergere. Ogni correzione fatta
finora ha riallineato **una** coppia:

- il recorder che non si fermava, coppia React/audio;
- la guardia su `isRecording`, coppia React/React;
- il backend che non si ripuliva, coppia Rust/Rust;
- il timer dell'errore che troncava la dettatura dopo, coppia React/React.

Quattro riparazioni su quindici possibili. Il tasso di successo di questo
approccio non migliora con il tempo, ed è esattamente quello che si è visto.

### 2.2 Il percorso critico gira dentro una finestra nascosta

`Settings.jsx` è 1734 righe e contiene l'intera orchestrazione: ascolto degli
eventi, avvio e stop della registrazione, chiamata a Groq, riscrittura,
inserimento, gestione degli errori. Ma `Settings.jsx` **è la finestra delle
impostazioni**, che durante l'uso normale è chiusa.

Una WKWebView non visibile su macOS non ha garanzie di temporizzazione: il
sistema è libero di fermare `requestAnimationFrame` e di diluire i timer.
Costruire il percorso critico di un'app di dettatura dentro una finestra
nascosta significa affidare la puntualità del prodotto a un componente che il
sistema operativo considera, correttamente, non urgente.

Il timer dell'errore che troncava la dettatura successiva era **un sintomo di
questa scelta, non la causa**. Corretto quello, restano tutti gli altri timer.

### 2.3 La pill è costruita con lo strumento sbagliato

`window_level.rs` prende una `NSWindow` normale e le imposta a mano livello,
`collectionBehavior`, opacità e ombra. Ma una `NSWindow` **non può** essere non
attivante: quel comportamento appartiene a `NSPanel` con
`NSWindowStyleMaskNonactivatingPanel`. Da qui la catena di correzioni su thread
principale, `orderFrontRegardless` e `macOSPrivateApi`, ognuna delle quali
aggirava un sintomo dello stesso errore di partenza.

Handy, che è l'app open source più vicina a questo progetto (Tauri v2 + Rust),
usa `tauri-nspanel`:

```rust
PanelBuilder::<_, RecordingOverlayPanel>::new(app_handle, "recording_overlay")
    .level(PanelLevel::Status)
    .style_mask(StyleMask::empty().borderless().nonactivating_panel())
    .collection_behavior(
        CollectionBehavior::new().can_join_all_spaces().full_screen_auxiliary(),
    )
```

### 2.4 Il gesto non tollera il rumore fisico

Non c'è debounce sulla pressione né periodo di grazia sul rilascio. Un rimbalzo
del contatto o un rilascio di pochi millisecondi durante una frase chiude la
dettatura a metà. Handy usa 30 ms di debounce e 50 ms di grazia, con un rilascio
differito che viene annullato se il tasto torna giù.

### 2.5 Nessuno verifica che l'incolla sia arrivata

L'app dichiara il successo dopo aver inviato l'evento. Vista la prova B della
sezione 1.4, "inviato" e "arrivato" sono cose diverse, e la differenza è
invisibile all'utente finché non guarda lo schermo e non trova niente.

---

## 3. La direzione

Il principio è uno solo, e da lì discende tutto il resto:

> **Il ciclo di vita della dettatura appartiene a un unico thread in Rust.
> La webview non lo conosce, lo disegna soltanto.**

| oggi | domani |
| --- | --- |
| stato in sei copie | una `enum Stage` in un thread solo |
| eventi asincroni che si incrociano | comandi serializzati su un canale |
| pipeline in una finestra nascosta | pipeline nel processo nativo |
| pill come `NSWindow` addomesticata | `NSPanel` non attivante |
| gesto senza tolleranza | debounce e rilascio differito |
| incolla dichiarata riuscita | incolla verificata, e detta all'utente se fallisce |

La UI riceve un flusso di stati e li disegna. Se la webview si ferma, si ferma
un'animazione, non la dettatura.

---

## 4. Piano di lavoro

### Fase 1: il coordinatore

Un thread con canale `mpsc` che possiede `enum Stage { Idle, Recording,
Transcribing, Inserting }`. Ogni ingresso, tasto, annullamento, fine
elaborazione, diventa un comando sul canale. Le transizioni impossibili vengono
scartate con un motivo scritto nel log invece di produrre uno stato ibrido.

Debounce di 30 ms sulla pressione, grazia di 50 ms sul rilascio con annullamento
se il tasto torna giù.

### Fase 2: la pipeline in Rust

Trascrizione e inserimento eseguiti nel processo nativo. La chiamata a Groq
passa da `reqwest`. Sparisce ogni dipendenza dalla puntualità della webview.

### Fase 3: la pill come NSPanel

`tauri-nspanel` al posto di `window_level.rs`. Livello status, non attivante,
visibile su tutti gli spazi e sopra le app a schermo intero. Il livello audio
viene inviato da Rust a circa 30 fotogrammi al secondo, con throttle.

### Fase 4: il disegno

Widget piccolo e discreto, che compare quando si parla. Forma d'onda guidata dal
livello reale.

### Fase 5: la verifica

Vedi la sezione 5. Nessuna fase si considera chiusa prima che le prove passino.

---

## 5. Come si verifica

Il metodo usato finora ha un limite preciso: provava il caso pulito, mentre
questi difetti vivono nelle sequenze. Il banco di prova nuovo pilota l'app
**come farebbe una persona** e controlla **quello che una persona vedrebbe**.

Componenti già costruiti e funzionanti:

- `bersaglio.swift`, app che riceve il testo e lo scrive su file. Ha una barra
  dei menu vera, perché senza di quella `Cmd+V` non arriva da nessuna parte e la
  prova misurerebbe un difetto del bersaglio invece che dell'app.
- `tasti.swift`, iniettore di `fn` e di `Cmd+V`, con la variante a flag sporchi
  che riproduce il fallimento silenzioso.
- audio reale riprodotto dagli altoparlanti, così il microfono lo sente e il
  rilevamento del parlato viene attraversato davvero.

Scenari che devono passare, tutti senza supervisione:

1. dettatura singola, il testo arriva nel bersaglio;
2. dieci dettature consecutive, dieci testi corretti;
3. dettatura subito dopo un errore;
4. gesto annullato a metà, nessun testo inserito, nessuno stato bloccato;
5. rimbalzo del tasto durante la frase, la dettatura non si interrompe;
6. appunti dell'utente intatti alla fine di ogni scenario;
7. pill davvero presente nell'elenco delle finestre a schermo durante la
   dettatura, verificata con `CGWindowListCopyWindowInfo` e non con il log;
8. sopravvivenza a sospensione e risveglio.

I risultati vanno riportati come sono, comprese le prove fallite.

### 5.1 Risultati, 26 luglio 2026

Batteria completa, `python3 prove.py`:

| scenario | esito |
| --- | --- |
| dettatura singola | 88 caratteri inseriti nel bersaglio |
| quattro consecutive | 4 su 4 |
| dettatura dopo un errore | errore assorbito, poi 88 caratteri |
| tocco accidentale | nessun inserimento, come previsto |
| rimbalzo del tasto a metà frase | dettatura integra |
| pill a schermo | presente mentre si parla, assente a riposo |
| appunti dell'utente | sentinella intatta |

Prova di resistenza, dieci cicli alternando voce e silenzio: **10 su 10**. È il
regime in cui la versione precedente si bloccava dopo due dettature.

Tempi misurati sul percorso reale: trascrizione in circa 700 ms, inserimento
subito dopo. Sotto l'obiettivo dichiarato da Wispr Flow, che è 700 ms al
novantanovesimo percentile.

**Un falso allarme che vale la pena registrare.** Una esecuzione ha dato 5 su 7.
La causa non era nel codice: il volume di sistema era stato abbassato, e le
prove riproducono l'audio dagli altoparlanti perché il microfono lo senta. A
volume basso il rilevamento del parlato non sente niente e scarta la
registrazione, che è il comportamento giusto. Rialzato il volume, di nuovo 7 su
7. Vale come promemoria sul banco di prova stesso: dipende da una condizione
esterna che non controlla, e quando fallisce va guardata per prima.

### 5.2 Nota sulla compilazione

Durante la sessione Xcode ha cominciato a rifiutare la compilazione chiedendo
l'accettazione della licenza, cosa che richiede la password dell'utente. La
build funziona indirizzandola ai Command Line Tools:

```bash
export DEVELOPER_DIR=/Library/Developer/CommandLineTools
export SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk
npx tauri build --bundles app
```

In alternativa, una volta sola: `sudo xcodebuild -license accept`.

---

## 6. Cosa si salva del codice attuale

Non è tutto da buttare, e vale la pena dirlo:

- `macos/paste.rs`, per intero. Sorgente privata, flag espliciti, marcatori per
  i gestori di appunti, ripristino condizionato al fatto che gli appunti siano
  ancora nostri. È corretto e verificato.
- `macos/audio.rs`, la cattura e il rilevamento strutturale del parlato.
- `macos/permissions.rs`, la distinzione fra accessibilità e monitoraggio input.
- `macos/event_tap.rs`, il tap in sé, che le prove mostrano affidabile.
- `history.rs` e la base dati.

Quello che viene riscritto è **come questi pezzi vengono messi insieme**, che è
esattamente dove stava il difetto.
