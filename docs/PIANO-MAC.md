# Therminal Voice → Mac: analisi e piano di porting e riprogettazione

Documento di lavoro. Data: 25 luglio 2026.
Repo di origine: `https://github.com/massimiliano/therminal-voice` (Massimiliano Bianchini, autore di `therminal`).
Workspace locale: `~/Desktop/personal/progetti/therminal-voice-mac`, branch `mac-port`, remote `upstream`.
Obiettivo: portare l'app su macOS e riprogettarla fino a reggere il confronto con Wispr Flow.

Tutto quello che segue è verificato leggendo il codice, compilandolo su questa macchina e interrogando le API reali. Le misure sono riportate in appendice.

---

## 1. Sintesi in dieci righe

Therminal Voice è un'app Tauri v2 (React + Rust) per dettatura: tieni premuta una scorciatoia, parli, l'audio va a Groq Whisper, il testo viene opzionalmente riscritto da un LLM e incollato nell'app attiva. Il codice è pulito, coerente e ben strutturato: vale la pena partire da qui invece di riscrivere.

Su Mac oggi **compila ma non funziona**. Tre difetti la rendono inutilizzabile, non lenta: l'incolla è cablato su `Ctrl+V`, l'ascolto delle scorciatoie a soli modificatori è compilato solo su Windows, e il target di build è solo l'installer Windows. In più c'è una scadenza esterna: il modello di riscrittura predefinito viene spento da Groq il **16 agosto 2026**, fra tre settimane.

Il piano è in sei fasi. Le prime due (circa una settimana) danno un'app che gira davvero su Mac. Le altre quattro colmano il divario con Wispr Flow su latenza percepita, qualità del testo, identità visiva e distribuzione.

---

## 2. Com'è fatta oggi

### Stack

| Livello | Tecnologia |
|---|---|
| Shell | Tauri 2.10.1, Rust edition 2021 |
| UI | React 18.3, Zustand 4.5, Tailwind 3.4, Vite 5.4 |
| Trascrizione | Groq `whisper-large-v3-turbo` via `@tauri-apps/plugin-http` |
| Riscrittura | Groq chat completions |
| Persistenza | `plugin-store` (settings.json) + SQLite via `rusqlite` (storico e statistiche) |
| Input globale | `tauri-plugin-global-shortcut` + `rdev` per i modificatori |
| Clipboard | `arboard` + `rdev::simulate` |

Circa 5.800 righe: 4.400 di frontend, 1.400 di Rust. Due commit, due release, zero fork, zero issue. Nessuna licenza dichiarata (rilevante se un giorno si vuole pubblicare).

### Il flusso

```
scorciatoia premuta
  └─ Rust keyboard.rs → emit "recording-start"
       └─ Settings.jsx riceve l'evento
            ├─ invoke save_clipboard        (salva la clipboard dell'utente)
            ├─ MediaRecorder start          (webm/opus, 128 kbps)
            └─ AudioContext + analyser      (livello audio per la forma d'onda)
scorciatoia rilasciata
  └─ emit "recording-stop"
       ├─ MediaRecorder stop → Blob
       ├─ POST /audio/transcriptions       (~1,4 s misurati)
       ├─ POST /chat/completions           (~0,6 s misurati, opzionale)
       ├─ invoke set_and_paste             (clipboard + Ctrl+V simulato)
       ├─ save_history_entry               (SQLite)
       └─ restore_clipboard dopo 500 ms
```

Due finestre: `settings` (1120×760, si nasconde alla chiusura) e `bubble` (168×42, senza decorazioni, trasparente, sempre in primo piano, trascinabile, posizione persistita).

### Cosa c'è già di buono

Merita di essere detto, perché condiziona la scelta di non riscrivere: gestione delle fasi con guardie contro doppie attivazioni e stop anticipati, ripristino della clipboard anche in caso di errore, difesa contro il prompt injection nella riscrittura (il testo dettato viene racchiuso in un tag XML con escaping e il system prompt vieta di eseguirlo), migrazioni SQLite con `PRAGMA table_info`, migrazione dei nomi legacy del database, i18n completo italiano e inglese, statistiche e grafici SVG scritti a mano, logging su file lato Rust e lato JS.

---

## 3. Cosa succede davvero su questo Mac

Ho compilato il progetto qui, su macOS 26.5.2 arm64, Rust 1.97: `cargo check` passa con exit 0. Ma passa perché il codice problematico è escluso dalla compilazione, non perché funzioni.

### 3.1 Bloccanti (l'app non è usabile)

**B1. L'incolla non funziona.** `src-tauri/src/clipboard.rs:70-73` simula `ControlLeft + V`. Su macOS l'incolla è `Cmd+V`. Il testo finisce nella clipboard e non compare da nessuna parte: l'utente vede la trascrizione riuscire e nulla apparire.

**B2. Le scorciatoie a soli modificatori sono disabilitate.** `src-tauri/src/keyboard.rs:408-413`: su tutto ciò che non è Windows, `start_modifier_shortcut_listener` è una funzione vuota. La prova arriva dal compilatore, che su Mac segnala `struct PressedModifiers is never constructed`, `method matches_pressed is never used`, `field modifier_listener_started is never read`. Tradotto: tutto il meccanismo "tieni premuto Ctrl+Shift e parla" è codice morto su Mac. Ed è esattamente il gesto su cui si regge Wispr Flow (che usa il tasto Fn).

**B3. Non esiste un bundle Mac.** `src-tauri/tauri.conf.json` ha `"targets": ["nsis"]`. Non c'è `.app`, non c'è `.dmg`. La CI (`.github/workflows/build.yml`) gira solo su `windows-latest` e pubblica solo `.exe` e `.msi`.

**B4. Manca la dichiarazione d'uso del microfono.** Il `tauri.conf.json` non ha una sezione `bundle.macOS.infoPlist`. Senza `NSMicrophoneUsageDescription` nell'Info.plist, al primo `getUserMedia` macOS termina il processo. L'app si chiude senza spiegazioni.

**B5. Il log viene scritto dentro il bundle.** `src-tauri/src/logger.rs:26-31` sceglie come percorso la cartella dell'eseguibile. Su Mac quella cartella è `Therminal Voice.app/Contents/MacOS/`: scrivere lì fallisce su un'app firmata, e se riesce invalida la firma. Va usato `app_log_dir()`.

### 3.2 Gravi (l'app funziona male o mente all'utente)

**G1. I modelli di riscrittura sono morti o in scadenza.** In `src/lib/constants.js:6-10` ci sono tre modelli. Ho interrogato l'API con la chiave fornita: `mixtral-8x7b-32768` non esiste più (spento il 20 marzo 2025), quindi selezionarlo produce un errore. `llama-3.3-70b-versatile` (il default) e `llama-3.1-8b-instant` sono ancora vivi ma Groq li spegne il **16 agosto 2026**. Fra tre settimane l'app smette di riscrivere per tutti gli utenti, su Windows compreso.

**G2. La sostituzione dei modelli non è un find-and-replace.** I sostituti indicati da Groq sono modelli con reasoning, e con la configurazione attuale si comportano male. Misurato: `qwen/qwen3.6-27b` col prompt dell'app ci mette 3,69 s e restituisce il proprio monologo `<think>` come se fosse il testo da incollare. `openai/gpt-oss-20b` di default brucia 203 token di ragionamento per correggere due virgole. Con `reasoning_effort` impostato tornano entrambi sotto il mezzo secondo. È un parametro che va aggiunto al client, non un ID da cambiare.

**G3. La pipeline gira dentro la finestra delle impostazioni.** Registrazione, chiamate HTTP, incolla e scrittura su database vivono tutti in `Settings.jsx`, una finestra che di norma è nascosta. macOS applica throttling ai WKWebView occlusi: timer e `requestAnimationFrame` rallentano, quindi il contatore dei secondi e la forma d'onda si degradano proprio nella condizione d'uso normale.

**G4. L'avvio automatico è nascosto su Mac.** `Settings.jsx:265` decide con `navigator.userAgent.includes("windows")` e nasconde la sezione altrove, mentre il plugin autostart è già configurato con `MacosLauncher::LaunchAgent` (`lib.rs:132-135`) e funzionerebbe.

**G5. L'editor di scorciatoie parla windowese.** `Settings.jsx:34-43`: i modificatori sono `["Ctrl","Shift","Alt","Win"]` e `Meta` viene tradotto in `Win`. Su Mac l'utente preme ⌘ e si vede scrivere "Win". Il default è `Ctrl+Shift+R`, che su Mac non è un gesto idiomatico.

**G6. Nessuna gestione dei permessi.** Microfono e Accessibilità su macOS vanno chiesti, verificati e spiegati. Oggi non c'è né richiesta né diagnostica: se l'Accessibilità è negata, `rdev::simulate` fallisce in silenzio e l'utente vede solo che non succede niente.

**G7. Testi cablati su Windows** in `src/i18n/translations.js`: "Startup on Windows", "sopra la barra di Windows".

### 3.3 Minori

`statsStore.addSession` è una funzione vuota chiamata da `Settings.jsx:484` (le statistiche in realtà le calcola il backend dallo storico: codice fuorviante da rimuovere). `RewriteOverlay.jsx` è un componente completo mai importato da nessuno. La bolla è creata con `visible: true` e non viene mai nascosta, quindi resta sullo schermo anche a riposo. I font sono caricati da Google Fonts via rete, quindi al primo avvio offline l'app non ha tipografia. `withGlobalTauri: false` con `csp: null` significa nessuna Content Security Policy.

---

## 4. Il divario con Wispr Flow

Quello che Wispr Flow fa e qui manca, in ordine di impatto:

| Area | Wispr Flow | Therminal Voice oggi |
|---|---|---|
| Attivazione | tasto Fn tenuto premuto, gesto a una mano | combinazione a tre tasti, e su Mac non funziona |
| Latenza percepita | testo che compare mentre parli | attesa a fine dettatura, trascrizione e riscrittura in serie |
| Inserimento | diretto nel campo attivo | clipboard più incolla simulato, con clipboard che rimbalza |
| Adattamento al contesto | tono diverso su Slack, Gmail, editor di codice | prompt unico per tutto |
| Vocabolario | dizionario personale, nomi propri, sigle | nessuno |
| Comandi | modifica del testo selezionato a voce | nessuno |
| Privacy | opzione su dispositivo | sempre in cloud |
| Identità | pill di sistema riconoscibile | pill generica sempre visibile |

Due cose contano più delle altre. La prima è **il gesto**: se per dettare servono tre dita, l'app non entra nell'abitudine. La seconda è **la latenza percepita**: oggi sono circa 2 secondi di nulla dopo che hai smesso di parlare (1,4 s di trascrizione più 0,6 s di riscrittura, in fila). Wispr Flow sembra istantaneo perché mostra il testo mentre lo produce.

---

## 5. La scelta architetturale

**Restiamo su Tauri e aggiungiamo un modulo nativo per la parte macOS che Tauri non copre.**

Riscrivere in SwiftUI darebbe l'integrazione migliore, ma butterebbe via 5.800 righe funzionanti, l'intero lavoro su storico e statistiche, l'i18n, e chiuderebbe la porta a Windows (dove l'app ha già utenti). Il rapporto costo/beneficio non torna: quello che serve davvero dal nativo sono tre cose puntuali (intercettare Fn, inserire testo via API di Accessibilità, chiedere i permessi), tutte risolvibili con un modulo Rust che chiama le API di sistema, senza cambiare linguaggio all'app.

Quindi:

- **Resta**: Tauri v2, React, la logica delle fasi, SQLite, i18n.
- **Nasce**: un crate `macos` dentro `src-tauri` con event tap su CoreGraphics per i tasti globali, inserimento testo via AXUIElement con ricaduta su Cmd+V, e verifica dei permessi.
- **Si sposta**: la pipeline di dettatura fuori dalla finestra impostazioni, in una finestra dedicata sempre viva e invisibile (oppure interamente in Rust, decisione a fine fase 2).
- **Si riscrive**: l'interfaccia, con criteri macOS invece che Windows.

---

## 6. Le sei fasi

### M0 · Ossigeno ✅ fatto il 25 luglio 2026

Serve a rendere l'app avviabile su Mac, senza ancora renderla buona.

1. `tauri.conf.json`: aggiungere i target `app` e `dmg`, la sezione `bundle.macOS` con `minimumSystemVersion` (14.0) e `infoPlist` contenente `NSMicrophoneUsageDescription` in italiano e inglese.
2. `clipboard.rs`: scegliere il modificatore in base al sistema (`MetaLeft` su macOS, `ControlLeft` altrove) con `cfg!(target_os)`.
3. `logger.rs`: usare `app.path().app_log_dir()` invece della cartella dell'eseguibile.
4. `constants.js`: sostituire i tre modelli con `openai/gpt-oss-20b`, `openai/gpt-oss-120b`, `qwen/qwen3.6-27b`; aggiungere `reasoning_effort` alla chiamata in `groq.js`; migrare le impostazioni salvate che puntano a modelli spenti.
5. Rimuovere `statsStore.addSession` e la sua chiamata.

**Esito verificato.** `npx tauri build --bundles app,dmg` produce `Therminal Voice.app` (23 MB) e `Therminal Voice_0.1.13_aarch64.dmg` (10 MB). L'Info.plist finale contiene `NSMicrophoneUsageDescription` e `LSMinimumSystemVersion 14.0`. L'app si avvia, apre entrambe le finestre, registra la scorciatoia, costruisce l'icona nella barra dei menu, e scrive il log in `~/Library/Logs/com.therminal.voice/` invece che dentro il bundle. Resta da provare l'incolla end-to-end, che richiede il permesso di Accessibilità concesso a mano: è il primo punto di M1.

Sul default di riscrittura la scelta è cambiata rispetto alla prima stesura, dopo il confronto qualitativo in appendice: **`qwen/qwen3.6-27b` con `reasoning_effort: "none"`**. Aggiunta anche una pulizia difensiva in `groq.js` che scarta il monologo `<think>` se un modello a reasoning lo lascia nella risposta, così quel testo non finisce mai incollato.

### M1 · Il gesto ✅ implementato, in attesa di un permesso

**Cosa serve saperlo prima**: su macOS un gesto di dettatura ha bisogno di **due** autorizzazioni distinte, e nessun messaggio d'errore lo dice.

- **Monitoraggio input** (`kTCCServiceListenEvent`): fa arrivare i tasti. Senza, `CGEventTapCreate` **riesce comunque** e restituisce un tap valido che non ricevera mai un evento. È il modo peggiore di fallire: l'app crede di funzionare.
- **Accessibilita** (`kTCCServiceAccessibility`): permette di scrivere il testo nell'app attiva.

Verificato sul posto: con accessibilita concessa e monitoraggio input negato, il tap si crea, il log dice "avviato", e gli eventi ricevuti restano zero.

**Un secondo ostacolo pratico**: con la firma ad-hoc che Tauri applica di default, ogni ricompilazione cambia l'identita dell'app e azzera i permessi concessi, quindi diventa impossibile provare due build di seguito. Risolto con un certificato di sviluppo locale (`Therminal Voice Dev`, creato nel portachiavi e dichiarato in `signingIdentity`): da li in poi il permesso sopravvive ai rebuild, verificato.

Implementato: event tap su thread dedicato con la sua run loop, riconoscimento di fn e delle combinazioni di soli modificatori, annullamento del gesto quando si preme un altro tasto, riattivazione automatica del tap quando il sistema lo sospende, pannello permessi con stato reale delle tre autorizzazioni e scorciatoia al pannello di sistema giusto, riavvio del listener senza riavviare l'app.

**Lezione sul callback**: il tap veniva sospeso dal sistema ogni pochi secondi finche il callback scriveva sul log a ogni evento. Dentro un event tap ogni operazione lenta si paga a ogni tasto premuto, e macOS stacca i tap che non stanno al passo.

### M1 (piano originale)

È la fase che decide se l'app diventa un'abitudine.

1. Nuovo modulo `src-tauri/src/macos/event_tap.rs`: `CGEventTapCreate` in ascolto di `flagsChanged` e `keyDown`, con la run loop su un thread dedicato (`CFRunLoopRun`), che riconosce il tasto Fn (`NX_SECONDARYFNMASK`) e le combinazioni di soli modificatori. Rimpiazza `rdev` su Mac, che in Tauri è noto per rompersi.
2. Rimuovere il `#[cfg(target_os = "windows")]` da tutto il percorso modifier-only e farlo puntare al nuovo modulo su Mac.
3. Default su Mac: **Fn tenuto premuto**. Alternative offerte: doppio ⌘, ⌥+Spazio.
4. `src-tauri/src/macos/permissions.rs`: `AXIsProcessTrustedWithOptions` per l'Accessibilità e `AVCaptureDevice.authorizationStatus` per il microfono, esposti come comandi Tauri.
5. Onboarding a due schermate: chiede i permessi, spiega perché servono, apre il pannello giusto delle Impostazioni di Sistema, e verifica che siano stati concessi.
6. `Settings.jsx`: cattura scorciatoie con simboli macOS (⌘ ⌥ ⌃ ⇧ fn) e `Meta → Cmd`.

Criterio di accettazione: tengo premuto Fn in Mail, parlo, rilascio, il testo compare al cursore. Nessun permesso concesso a mano dal terminale.

### Come si inserisce il testo: verifica e correzione di rotta

Il piano proponeva l'inserimento diretto via API di Accessibilita, descrivendo la clipboard come un ripiego. **È l'opposto**, e la verifica lo ha dimostrato.

`AXUIElementSetAttributeValue` su `AXSelectedText` non fallisce: **riesce senza inserire nulla**. In VS Code, Google Docs, Pages e in generale nelle app che disegnano il testo per conto proprio, la chiamata restituisce successo e il testo non compare da nessuna parte. Un errore che non si può intercettare non lascia modo di ripiegare: la dettatura sparisce e nessuno se ne accorge.

Le implementazioni serie lo sanno:

- **VoiceInk** (5.670 stelle, l'alternativa open source più diffusa a Wispr Flow): `AXUIElementSetAttributeValue` compare **zero volte** nel suo codice. L'API di Accessibilità la usa solo per leggere il contesto dello schermo. L'inserimento passa sempre da appunti più Cmd+V.
- **Wispr Flow**: richiede l'accessibilità proprio per simulare i tasti, "salva gli appunti precedenti prima di incollare e li ripristina dopo", e se l'inserimento fallisce ripetutamente lascia il testo negli appunti avvisando l'utente.

Quindi la clipboard non è un compromesso, è il meccanismo che funziona ovunque. Il punto non è evitarla: è usarla senza calpestare il lavoro dell'utente. Adottato, ispirandosi a VoiceInk:

| Accorgimento | Perché |
|---|---|
| Snapshot di **tutte** le rappresentazioni, non solo del testo | salvare solo la stringa perde immagini, file e formattazione |
| Ripristino **condizionato** a un marcatore di sessione | se l'utente copia qualcosa fra l'incolla e il ripristino, vince lui |
| Marcatori `TransientType` e `AutoGeneratedType` | ogni dettatura finirebbe nella cronologia dei gestori di appunti |
| Codice tasto fisico invece del carattere "v" | alcuni layout rimappano i tasti quando Command è premuto |
| Sorgente eventi privata | non altera i modificatori che l'utente sta tenendo premuti |
| 100 ms prima di incollare, 10 ms fra i tasti, 280 ms prima del ripristino | tempi presi da un'implementazione provata sul campo |

Verificato end-to-end riproducendo una voce dagli altoparlanti: 90 frame vocali riconosciuti, testo inserito in Chrome, appunti ripristinati identici a prima.

### M2 · Latenza (in corso)

Già fatto e misurato: **inserimento diretto via API di Accessibilita** con ricaduta automatica sull'incolla simulato dove il campo non accetta scrittura, e **registrazione a 48 kbps mono 16 kHz** invece di 128 kbps stereo. Sul secondo punto, misurato sullo stesso campione: testo trascritto identico parola per parola, richiesta da 153 KB a 50 KB, latenza di trascrizione da 1,92 s a 0,99 s. Whisper lavora comunque a 16 kHz mono: tutto il resto erano byte caricati per essere buttati.

Corretto anche un difetto che si presentava come errore incomprensibile: un tocco al gesto invece di una tenuta produce un file audio senza frame, e l'API rispondeva `could not process file - is it a valid media file?`. Ora la durata minima viene verificata prima di chiamare la rete, con un messaggio che dice cosa fare.

Restano: streaming della trascrizione durante la registrazione, riscrittura in streaming, salto della riscrittura quando il testo grezzo è già pulito, pipeline fuori dalla finestra impostazioni.

### M2 (piano originale)

Obiettivo dichiarato: **primo testo visibile entro 300 ms dal rilascio, testo completo entro 900 ms** per una dettatura di 10 secondi. Oggi siamo a circa 2.000 ms.

1. **Inserimento diretto**: `AXUIElementSetAttributeValue` con `kAXSelectedTextAttribute` sull'elemento a fuoco. Elimina il giro sulla clipboard, che oggi comporta salvataggio, sostituzione, incolla, ripristino dopo 500 ms, con la clipboard dell'utente che balla. Ricaduta automatica su Cmd+V dove l'API di Accessibilità non risponde (Electron e alcune app Java).
2. **Streaming della trascrizione**: caricare l'audio in chunk durante la registrazione invece di aspettare la fine. Su una dettatura di 10 secondi questo toglie quasi tutto il tempo di rete percepito.
3. **Riscrittura in streaming**: `stream: true` sulle chat completions e inserimento progressivo, invece di attendere la risposta intera.
4. **Riscrittura opzionale e non bloccante**: se il testo grezzo è già pulito (frase breve, senza esitazioni), saltare del tutto la riscrittura. Regola misurabile, non un giudizio a occhio.
5. **Pipeline fuori dalla finestra impostazioni**: finestra `engine` invisibile e sempre viva, oppure registrazione lato Rust con `cpal`. Da decidere con un test di throttling reale.

Criterio di accettazione: cronometro sui numeri sopra, misurati con la stessa procedura dell'appendice.

### M3 · Qualità del testo (3-4 giorni)

1. **Dizionario personale**: elenco di termini, nomi, sigle, passato a Whisper nel campo `prompt` e usato in una correzione post-trascrizione. È il singolo miglioramento più sentito su nomi propri e gergo di lavoro.
2. **Adattamento all'app attiva**: leggere il bundle identifier dell'app in primo piano (`NSWorkspace.frontmostApplication`) e scegliere un profilo di tono. Slack informale, Mail formale, editor di codice nessuna riscrittura e niente maiuscole automatiche. Profili modificabili dall'utente.
3. **Snippet e sostituzioni**: "firma standard" che diventa un blocco di testo.
4. **Comandi vocali sul testo selezionato**: leggo la selezione via Accessibilità, la mando all'LLM con l'istruzione dettata, sostituisco. È la funzione "Command Mode" di Wispr Flow.
5. **Filtro esitazioni** deterministico prima dell'LLM, per non pagare token su "ehm".
6. **Motore di trascrizione intercambiabile.** Ho confrontato Groq Whisper con ElevenLabs Scribe sullo stesso campione, usando la chiave già presente in `~/Desktop/personal/progetti/speech-to-text/.env`: Whisper turbo impiega 1,37 s e scrive "Grook", Scribe v2 impiega 2,01 s e scrive "Groq" correttamente. Un campione solo, quindi indicativo, ma la direzione è chiara: Scribe è più accurato sui nomi propri, Whisper è più veloce. La scelta giusta non è sostituire un motore con l'altro, è rendere il motore un'impostazione: Whisper come default per la latenza, Scribe per chi detta molti termini tecnici, e il dizionario personale del punto 1 a colmare il divario su Whisper (il campo `prompt` di Whisper accetta un glossario, ed è il modo previsto per farlo).

### M4 · Interfaccia (4-5 giorni)

Dettagliata al punto 7.

### M5 · Distribuzione (2 giorni)

1. Binario universale (`aarch64` + `x86_64`).
2. Firma con Developer ID, `hardened runtime`, entitlement per microfono e Apple Events, notarizzazione e stapling.
3. DMG con sfondo e posizionamento icone.
4. CI: matrice macOS più Windows, con i segreti di firma su GitHub.
5. Aggiornamenti automatici con `tauri-plugin-updater` e chiavi di firma degli update.
6. Licenza da concordare con l'autore, e crediti.

**Da chiarire con Massimiliano prima della fase M5**: il repo non ha licenza, quindi formalmente non c'è permesso di ridistribuire. Se il lavoro rientra nel suo progetto (contributo upstream o fork concordato) il punto decade, ma va messo per iscritto prima di pubblicare qualsiasi build.

---

## 7. Design e grafica

### Il problema di oggi

L'estetica attuale è "terminale": fondo #071113, griglia CRT sul body, accento teal e oro, angoli molto arrotondati (30 px), ombre profonde, glow. Ha una sua coerenza col nome, ma su Mac comunica "app portata da Windows", ed è il contrario di quello che serve a un'app che deve stare sopra a tutte le altre senza dare fastidio. Nove sezioni a fisarmonica in colonna singola non sono l'idioma macOS: lì le impostazioni hanno una barra laterale.

### Il concetto

**La temperatura del testo.** La dettatura è un passaggio di stato: la voce è calda, viva, imprecisa; il testo è freddo, fermo, definitivo. L'interfaccia racconta questo passaggio invece di decorarlo. La pill si scalda quando parli e si raffredda quando il testo è pronto e inserito. Non è un vezzo: è il feedback di stato, e sostituisce le spinner e i colori-semaforo generici.

Riusa i due colori che il progetto ha già (ambra e teal) dandogli un significato, invece di ereditarli come palette.

### Token

**Colore**

| Nome | Valore | Uso |
|---|---|---|
| `ink` | `#0B0E11` | superficie base, con vibrancy di sistema sotto |
| `ink-raised` | `#141920` | schede e campi |
| `ember` | `#E08A3C` | voce attiva: registrazione, livello audio |
| `ember-dim` | `#8A5526` | tracce e stati di riposo del caldo |
| `slate` | `#7FA6A0` | testo pronto, conferme, stato freddo |
| `bone` | `#ECEFEA` | testo primario |
| `bone-mute` | `#8A938F` | testo secondario |

Una sola coppia calda/fredda, nient'altro. Niente gradienti su pulsanti, niente glow: quelli restano un privilegio esclusivo della pill, che è l'unico elemento che deve farsi notare.

**Tipografia**

- Corpo interfaccia: **SF Pro** (di sistema, coerente con macOS, zero download, presente offline).
- Titoli e testo dettato: **iA Writer Quattro** (Apache 2.0, incorporata nel bundle). È una duospaced: sta a metà tra proporzionale e monospazio, esattamente come la dettatura sta tra parlato e scritto. Dà carattere senza sembrare né un terminale né un editoriale.
- Metriche e tempi: **iA Writer Mono**, per l'allineamento delle cifre.

Scala: 32 / 22 / 16 / 13 / 11, interlinea 1,5 sul corpo. Niente `tracking` esagerato sugli occhielli (oggi arriva a 0,28em, che è manierismo).

**Layout**

Finestra impostazioni 980×680, barra laterale nativa a sinistra con cinque voci, contenuto a destra in colonna singola larga max 640 px.

```
┌──────────────┬────────────────────────────────────┐
│ ◆ Dettatura  │  Dettatura                         │
│   Voce       │  ┌──────────────────────────────┐  │
│   Testo      │  │  fn                          │  │
│   Storico    │  │  Tieni premuto e parla       │  │
│   Info       │  └──────────────────────────────┘  │
│              │                                    │
│              │  Microfono      MacBook Pro    ▾   │
│              │  Lingua         Italiano      ▾   │
│              │                                    │
│              │  Permessi                          │
│              │  ● Microfono          Concesso     │
│              │  ● Accessibilità      Concesso     │
└──────────────┴────────────────────────────────────┘
```

Lo storico non è una tabella: è una colonna di trascritti che si legge come un diario, con l'orario a margine sinistro in mono e il testo in Quattro. Rende evidente quello che l'app produce davvero, cioè testo.

### La pill

È l'unica cosa che l'utente vede il 95% del tempo, e quindi è l'identità dell'app.

- **A riposo non esiste.** Nessuna pill sullo schermo quando non stai dettando (oggi c'è sempre). Appare con una crescita di 180 ms.
- **Mentre parli**: 132×36, vetro scuro, otto barre di livello in `ember`. Le barre reagiscono al livello reale, con caduta lenta.
- **Mentre trascrive**: le barre collassano in una linea che si raffredda da `ember` a `slate` da sinistra a destra. La direzione della transizione è la stessa in cui scorre il testo: il gesto significa "sta diventando testo".
- **Mentre appare il testo**: le parole trascritte scorrono dentro la pill in Quattro, piccole, come un ticker. È il segnale che qualcosa sta succedendo, ed è quello che rende i 900 ms accettabili.
- **Errore**: la pill non lampeggia di rosso. Si allarga e scrive la causa in una riga ("Nessuna voce rilevata", "Chiave API non valida"), e resta finché non la scacci. Gli errori non si scusano e non sono vaghi.
- Segue il display attivo e si posiziona sopra la Dock, non al centro dello schermo.

**Il rischio estetico**, dichiarato: niente icona a microfono, da nessuna parte. Nemmeno nel Dock o nella barra dei menu. Il simbolo dell'app è la barra di livello che si raffredda. Un'app di dettatura che non mostra mai un microfono è memorabile proprio perché tutte le altre lo fanno.

### Presenza nel sistema

Icona nella barra dei menu (non nel Dock: `LSUIElement`), che cambia forma durante la dettatura. Menu con stato dei permessi, ultima trascrizione da copiare, avvio automatico, impostazioni, esci.

### Testi

Sostituzione completa. La sezione "Live / Debug" oggi mostra all'utente finale un pannello di debug con una descrizione vuota. Diventa "Prova la dettatura". "Startup on Windows" diventa "Apri all'accesso". La label dice cosa fa il controllo, e il nome dell'azione resta lo stesso dal pulsante alla conferma.

### Accessibilità

Focus visibile su tutti i controlli, `prefers-reduced-motion` già rispettato in `index.css` e da mantenere, contrasto minimo 4,5:1 sul testo (da verificare: `bone-mute` su `ink-raised` va misurato), VoiceOver sulla pill che annuncia i cambi di fase.

---

## 8. Rischi

| Rischio | Impatto | Mitigazione |
|---|---|---|
| Spegnimento modelli Groq il 16/08/2026 | l'app smette di riscrivere ovunque | fase M0, prima di tutto il resto |
| Event tap CoreGraphics ostico da integrare in Tauri | slitta la fase M1 | prototipo isolato di mezza giornata prima di integrarlo; ricaduta su combinazione a due tasti |
| Inserimento via Accessibilità non funziona in alcune app | testo che non compare | ricaduta automatica su Cmd+V, con elenco delle app note |
| Firma e notarizzazione senza account sviluppatore | niente distribuzione | l'account serve solo in M5; per l'uso personale basta la firma ad-hoc |
| Repo senza licenza | non ridistribuibile | accordo scritto con l'autore prima di M5 |
| Throttling dei WKWebView nascosti | contatore e forma d'onda a scatti | misurare in M2, se serve spostare la registrazione in Rust |

---

## Appendice A · Misure

Raccolte il 25 luglio 2026 da questa macchina (macOS 26.5.2 arm64, rete domestica), con la chiave Groq fornita.

**Trascrizione**, campione di 11,3 secondi in italiano, webm/opus 128 kbps, 223 KB:

| Motore | Latenza totale | Resa sul termine tecnico |
|---|---|---|
| Groq `whisper-large-v3-turbo` | 1,37 s | "Grook" |
| Groq `whisper-large-v3` | 1,88 s | "Grook" |
| ElevenLabs `scribe_v2` | 2,01 s | **"Groq"** |
| ElevenLabs `scribe_v1` | 2,07 s | **"Groq"** |

**Riscrittura, latenza**, frase dettata con esitazioni, 3 righe:

| Modello | Configurazione | Latenza | Token generati | di cui ragionamento | Esito |
|---|---|---|---|---|---|
| `llama-3.3-70b-versatile` | attuale | 0,61 s | 54 | 0 | ok, ma **spento il 16/08/2026** |
| `llama-3.1-8b-instant` | attuale | 0,43 s | 49 | 0 | ok, ma **spento il 16/08/2026** |
| `openai/gpt-oss-20b` | default | 1,02 s | 259 | 203 | funziona, spreca token |
| `openai/gpt-oss-20b` | `reasoning_effort: low` | 0,47 s | 61 | 12 | buono |
| `openai/gpt-oss-120b` | `reasoning_effort: low` | 0,77 s | 60 | 8 | buono |
| `qwen/qwen3.6-27b` | default | 3,69 s | 1694 | 0 | **rotto**: restituisce il `<think>` come testo |
| `qwen/qwen3.6-27b` | `reasoning_effort: none` | 0,38 s | 36 | 0 | il più veloce |

**Riscrittura, qualità.** La latenza da sola non basta a scegliere. Ho dettato una frase di lavoro realistica con esitazioni, ripartenze, punteggiatura assente e un nome di prodotto storpiato da Whisper ("Vercell" per Vercel, "sulla api" per sull'API), con l'istruzione esplicita di rimuovere le esitazioni. Tre esecuzioni per modello.

| Modello | Latenza mediana | Corregge "Vercell" | Corregge "sulla API" | Rimuove le esitazioni |
|---|---|---|---|---|
| `qwen/qwen3.6-27b` `none` | **0,48 s** | sì | sì, `sull'API` | **sì, tutte** |
| `openai/gpt-oss-120b` `low` | 0,66 s | sì | sì, `sull'API` | no, tiene "però, cioè" |
| `openai/gpt-oss-20b` `low` | 0,78 s | sì | no, `sulla API` | no, tiene "senti", "ah" |
| `llama-3.3-70b-versatile` | 0,58 s | **no** | no, `sulla API` | no, e altera il testo con un "Inoltre" non detto |

`qwen/qwen3.6-27b` con `reasoning_effort: "none"` vince su entrambi gli assi ed è il nuovo default. È anche l'unico che esegue l'istruzione di rimozione delle esitazioni come scritta. Da notare che il modello attualmente in uso è l'ultimo della lista: la sostituzione forzata dalla deprecazione è, per fortuna, anche un miglioramento.

Nota operativa: sul piano gratuito il rate limit si raggiunge in fretta con test ripetuti (`groq/compound-mini` e `gpt-oss-120b` hanno restituito 429 durante il benchmark). Nell'uso normale non è un problema, ma va gestito con un messaggio d'errore comprensibile invece del testo grezzo dell'API.

Modelli realmente disponibili sull'account al momento della verifica: 15 in totale, di cui 2 audio (`whisper-large-v3`, `whisper-large-v3-turbo`). `mixtral-8x7b-32768`, presente nel menu dell'app, non è nell'elenco.

**Ambiente di build verificato**: Node 26.5.0, Rust 1.97.0, target `aarch64-apple-darwin` e `x86_64-pc-windows-msvc` installati, Swift 6.3.3. Xcode completo **non installato** (solo Command Line Tools): sufficiente per compilare, da verificare per la firma in M5.

## Appendice B · Riferimenti puntuali

| Cosa | File |
|---|---|
| Incolla cablato Ctrl+V | `src-tauri/src/clipboard.rs:70-73` |
| Listener modificatori escluso su Mac | `src-tauri/src/keyboard.rs:408-413` |
| Percorso log dentro il bundle | `src-tauri/src/logger.rs:26-31` |
| Target di bundle solo Windows | `src-tauri/tauri.conf.json` |
| CI solo Windows | `.github/workflows/build.yml` |
| Modelli deprecati | `src/lib/constants.js:6-10` |
| Rilevamento sistema da userAgent | `src/components/Settings.jsx:265-266` |
| Modificatori windowesi | `src/components/Settings.jsx:34-43` |
| Pipeline dentro la finestra impostazioni | `src/components/Settings.jsx:427-565` |
| Pill mai nascosta | `src/lib/bubbleWindow.js:66` |
| Componente mai usato | `src/components/RewriteOverlay.jsx` |
| Funzione vuota chiamata | `src/stores/statsStore.js` e `src/components/Settings.jsx:484` |
