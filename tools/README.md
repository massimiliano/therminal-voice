# Banco di prova

Pilota l'app come farebbe una persona e controlla quello che una persona
vedrebbe: il testo che arriva davvero nel campo di un'altra applicazione, la
pill davvero presente fra le finestre a schermo, gli appunti davvero intatti.
Non si fida dei log per decidere se una prova e passata, li usa solo per
raccontare cosa e successo quando fallisce.

Esiste perche il metodo precedente aveva un limite preciso: provava il caso
pulito, mentre i difetti di questa app vivono nelle sequenze. Dettature
consecutive, dettatura subito dopo un errore, rilascio del tasto che rimbalza a
meta frase.

## Preparazione

```bash
cd tools
swiftc -O bersaglio.swift -o bersaglio
swiftc -O tasti.swift     -o tasti
swiftc -O finestre.swift  -o winck
swiftc -O leggi.swift     -o leggi
swiftc -O sotto.swift     -o sotto

# Due frasi registrate, che il microfono sentira dagli altoparlanti.
say -v Alice -o prova1.aiff "Questo è un test di dettatura per verificare che la trascrizione funzioni correttamente."
say -v Alice -o prova2.aiff "Seconda prova, con una frase diversa per distinguere le due trascrizioni."

# Una dettatura da mezzo minuto, sei frasi con una pausa fra l'una e l'altra.
# Le frasi stanno in prove.py, che poi controlla che siano arrivate tutte.
python3 -c "import prove, subprocess; subprocess.run(['say', '-v', 'Alice', '-o', 'prova-lunga.aiff', ' [[slnc 600]] '.join(prove.FRASI_LUNGHE)], check=True)"
```

Se `swiftc` si rifiuta chiedendo la licenza Xcode, usa la toolchain dei Command
Line Tools, che non la richiede:

```bash
DEVELOPER_DIR=/Library/Developer/CommandLineTools swiftc -O tasti.swift -o tasti
```

L'app va installata in `/Applications`, non lanciata da `tauri dev`: in sviluppo
non esiste un bundle firmato, quindi i permessi di sistema non sono
rappresentativi di niente.

## Esecuzione

```bash
python3 prove.py                 # tutti gli scenari
python3 prove.py singola pill    # solo quelli indicati
```

## Scenari

| nome | cosa verifica |
| --- | --- |
| `singola` | una dettatura, il testo arriva nel campo di un'altra app |
| `consecutive` | quattro di fila, il caso in cui l'app si bloccava |
| `dopo-errore` | una dettatura muta non deve rovinare quella dopo |
| `tocco` | un tocco brevissimo non inserisce niente e non e un errore |
| `rimbalzo` | il dito si allenta a meta frase, la dettatura non si spezza |
| `lunga` | mezzo minuto di fila arriva intero, inizio e fine compresi |
| `annulla` | fn piu un altro tasto abbandona il gesto, e il testo non arriva |
| `modificatore` | un modificatore sfiorato a meta frase non annulla la dettatura |
| `combinazione` | fn e un modificatore premuti insieme restano una combinazione di tasti |
| `recupero` | una dettatura annullata per sbaglio si riprende con Ctrl+Cmd+V |
| `pill` | presente a riposo e in dettatura, fasi corrette |
| `schermo` | la pill sta tutta nello schermo e la sua finestra non cambia mai misura né posto |
| `passanti` | un clic sulla tela trasparente della pill arriva a quello che c'è sotto, uno sulla testina no |
| `doppio-clic` | un clic sulla pill a riposo non fa niente, due aprono la finestra |
| `trascina` | la pill si sposta, resta dove la si lascia, e il nastro cambia verso secondo il posto |
| `stato` | la pill vera dichiara cosa sta facendo, e se c'è una dettatura da recuperare |
| `prontezza` | l'app dichiara da sola se e pronta a dettare |
| `appunti` | il contenuto degli appunti dell'utente sopravvive |

## Una cosa da sapere quando fallisce

Il banco riproduce l'audio **dagli altoparlanti** perche il microfono lo senta,
quindi dipende da una condizione che non controlla. Con il volume di sistema
basso il rilevamento del parlato non sente niente e scarta la registrazione,
che e il comportamento giusto: le prove falliscono mentre l'app funziona.

E' successo davvero, due volte. Quando qualcosa fallisce, il volume va guardato
per primo, e il log lo conferma in un colpo d'occhio:

```
analisi parlato: fondo 0.0001, soglia 0.0200, frame attivi 0
```

`frame attivi 0` significa che il microfono ha registrato silenzio digitale.

## Cosa lascia in giro

Il banco usa l'app vera, quindi lascia tracce vere: le frasi di prova finiscono
nella cronologia dell'app, gli appunti vengono sovrascritti dalla sentinella
dello scenario `appunti`, e l'app viene riavviata con la finestra delle
impostazioni aperta. Le prove della pill muovono il puntatore vero e lo
rimettono dov'era; `trascina` sposta la pill e la riporta al suo posto, e se
fallisce a metà lo dice, perché in quel caso va rimessa a mano. Dopo una corsa su un computer che si usa davvero conviene
togliere le frasi di prova dalla cronologia e riavviare l'app.

Lo scenario `dopo-errore` e gli altri che contano sul silenzio dipendono dalla
stanza: una voce o un televisore in lontananza vengono registrati, e se sono
abbastanza forti vengono anche trascritti.

## Gli strumenti per la pill

`tasti` muove anche il mouse: `dove`, `vai X Y`, `clic X Y`, `doppio X Y`,
`trascina X1 Y1 X2 Y2`, in punti dello schermo con l'origine in alto a
sinistra. Prima di cliccare lascia il puntatore fermo quasi mezzo secondo: la
pill guarda dove sta il puntatore qualche volta al secondo, e un clic arrivato
prima che se ne accorga passa a quello che c'è sotto, come deve.

`sotto` è una finestra che si mette esattamente sotto la tela della pill e
scrive una riga per ogni clic che riceve. È l'unico modo di sapere se un clic
sulla tela trasparente è passato: da fuori, una finestra che ruba i clic e una
che li lascia passare sono identiche.

Dove sta la testina lo dice l'app nel log, alla nascita e dopo ogni
spostamento (`testina a X, Y, nastro verso destra`), ed è da lì che le prove
prendono le coordinate.

## Guardare la finestra vera senza catture

`leggi` elenca quello che l'app installata mostra davvero, passando
dall'accessibilità di macOS: titoli, testi e controlli della finestra
principale, oppure le voci del menu nella barra dei menu. Chiude la domanda che
il browser di sviluppo lascia aperta, cioè se la finestra installata mostra la
stessa interfaccia vista in anteprima. Una cattura dello schermo fa comparire un
avviso di sistema a chi sta usando il Mac, questa lettura no.

```bash
./leggi                # la finestra principale, se è aperta
./leggi 80 Motore      # preme "Motore" nella colonna, poi legge 80 righe
./leggi --menu         # le voci del menu nella barra dei menu
./leggi --pill         # la riga con cui la pill si descrive in questo momento
```

Non chiede permessi (se il processo non è autorizzato all'accessibilità esce) e
non stampa mai il contenuto dei campi, che possono contenere una chiave API.
Dice cosa c'è nella finestra, non come appare: colori, allineamenti e
proporzioni si controllano nel browser di sviluppo.

## Leggere l'uso vero

`rapporto-uso.py` rilegge il log dell'app e dice cosa e successo alle
dettature: da quale strada e arrivato il testo e in quanto tempo, quante volte
il tempo reale ha rinunciato e perche, quante dettature sono fallite, annullate
o recuperate, e in quali applicazioni il testo e stato ripescato subito dopo
l'inserimento. E il modo di controllare, dopo qualche settimana, se le soglie
scelte reggono.

```bash
python3 rapporto-uso.py        # ultimi 7 giorni
python3 rapporto-uso.py 30     # ultimi 30
python3 rapporto-uso.py tutto
```

Non stampa mai il testo delle dettature.

## Le volte che il banco ha mentito, e come

La prima: `tasti` spediva l'evento del tasto e terminava subito. Ogni tanto il
processo finiva prima che l'evento fosse consegnato, e l'evento spariva. Da
fuori sembrava un guasto dell'app: una pressione di fn mai arrivata, oppure un
rilascio perso che lasciava la dettatura aperta per mezzo minuto, tre eventi su
ventidue in una corsa. Ora `tasti` aspetta sessanta millisecondi dopo ogni
invio.

La seconda: lo scenario `rimbalzo` lanciava `tasti` due volte, e fra il rilascio
e la nuova pressione passava il tempo di avvio del secondo processo, piu del
periodo di grazia che la prova voleva misurare. L'app trattava il rimbalzo come
un rilascio vero, a ragione, e la frase arrivava spezzata. La prova passava lo
stesso perche le bastavano quindici caratteri. Ora il rimbalzo e un comando
solo, `tasti fnbounce`, con i due eventi a 25 millisecondi, e la prova pretende
la frase intera.

C'è stata anche una terza volta, presa prima che facesse danni. Lo scenario
`pill` riconosceva la pill dal nome della finestra, "Therminal Voice". Con la
0.4.0 la finestra principale ha preso lo stesso nome, e siccome il banco avvia
l'app con quella finestra aperta, la prova sarebbe passata anche senza nessuna
pill a schermo. Ora la pill si riconosce dal livello della finestra: è un
pannello flottante sopra le finestre normali.

Vale come regola per il resto: una soglia larga su "e arrivato del testo" fa
passare anche il testo sbagliato.

## Provare il tempo reale senza altoparlanti

Il client di ElevenLabs Scribe si prova anche con un file al posto del
microfono, senza permessi di sistema e senza far rumore. E il modo piu rapido
per controllare una modifica a `src-tauri/src/scribe.rs`:

```bash
cd ../src-tauri
ELEVENLABS_API_KEY=... SCRIBE_WAV=/percorso/frase.wav \
  cargo test --lib scribe::tests::dal_vivo -- --ignored --nocapture
```

Il file deve essere WAV mono a 16 kHz (`afconvert -f WAVE -d LEI16@16000 -c 1
frase.aiff frase.wav`). L'audio viene consegnato al ritmo reale, quindi la prova
dura quanto il file. Stampa l'attesa dopo il rilascio, il numero di segmenti e
il testo; se lo streaming rinuncia, dice perche e prova la strada di riserva.
`SCRIBE_KEYTERMS=a,b,c` passa i termini da riconoscere.

Due script fanno il resto, entrambi con le chiavi nelle variabili d'ambiente:

- `sonda-scribe.mjs` spedisce un file e stampa ogni messaggio del servizio con
  il suo istante. E lo strumento con cui sono stati trovati i comportamenti non
  documentati descritti in `docs/TEMPO-REALE.md`, e serve a ricontrollarli
  quando il modello cambia.
- `confronto-motori.mjs` misura attesa e parole sbagliate di piu motori sullo
  stesso audio.
