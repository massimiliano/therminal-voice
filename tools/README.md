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
