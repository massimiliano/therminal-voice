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
| `pill` | presente a riposo e in dettatura, fasi corrette |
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

## Due volte il banco ha mentito, e come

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
