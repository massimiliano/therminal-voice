# Dettature che non si perdono

La 0.2.0 ha reso la dettatura veloce. La 0.3.0 si occupa di quello che il log
di quattro mesi d'uso diceva di più grave: le frasi dette e mai arrivate, e
quelle arrivate senza che nessuno le avesse dette. Le misure e le prove sono
del 29 novembre 2026.

## Cosa diceva il log

3.566 dettature inserite dal 26 luglio al 28 novembre. Attorno a quelle:

| cosa è successo | quante volte | quanto è costato |
| --- | --- | --- |
| trascrizione fallita per un errore di rete | 28 | 525 secondi di parlato buttati, la più lunga da 52. Solo 12 ridettate entro un minuto |
| annullata perché insieme a fn è arrivato un modificatore | 51 | 22 dopo più di un secondo di registrazione, 9 dopo più di cinque, le due più lunghe a 28 e 31 secondi |
| testo ripescato con Ctrl+Cmd+V | 57 | 43 entro quindici secondi dall'inserimento: non era arrivato dove serviva |
| testo inventato dal modello su un suono debole | 9 | sette volte "Grazie." incollato in mezzo al lavoro |

Si rifà con `tools/rapporto-uso.py tutto`.

## L'audio resta finché il testo non è arrivato

Prima la registrazione veniva consumata dalla richiesta di trascrizione: se la
richiesta falliva, l'audio non esisteva più. Ora viene messo da parte prima di
tentare qualunque cosa, e buttato solo quando il testo è stato inserito
(`src-tauri/src/pending.rs`).

- **Errore che può passare da solo** (rete assente, tempo scaduto, servizio
  sovraccarico): si riprova una volta dopo 1,2 secondi, senza chiedere niente.
  Solo se il primo fallimento è stato rapido: dopo un tempo scaduto l'utente ha
  già aspettato abbastanza.
- **Se fallisce ancora**: la pill dice perché e come rimediare, per esempio
  "Senza connessione. ⌃⌘V per riprovare". L'audio resta per trenta minuti.
- **Ctrl+Cmd+V** era "incolla l'ultima dettatura". Lo è ancora, con una
  precisazione: l'ultima dettatura è quella fatta per ultima, anche se non è mai
  diventata testo. Se il suo audio è da parte, la scorciatoia lo trascrive
  adesso invece di incollare il testo di prima.
- **Annullata per sbaglio**: una dettatura annullata dopo almeno due secondi di
  parlato resta da parte per un minuto e mezzo, e la pill lo dice
  ("Annullata. ⌃⌘V la recupera"). Poco tempo di proposito: annullare può essere
  stato voluto, e la scorciatoia deve tornare presto a fare quello che ha sempre
  fatto.

Un posto solo, non una coda: chi resta senza rete di solito ripete due o tre
volte la stessa frase, e ritrascriverle tutte la incollerebbe tre volte. In
memoria e non su disco: chiudere l'app perde l'audio, ed è voluto, perché una
registrazione della voce lasciata su disco senza scadenza costa più di quanto
vale una comodità rara.

Gli errori ora dicono se riprovare ha senso (`src-tauri/src/failure.rs`). Prima
una rete caduta per due secondi e una chiave sbagliata finivano nella stessa
stringa.

## Un modificatore sfiorato non annulla più

La regola era: fn insieme a un altro modificatore non è una dettatura. Giusta
per una combinazione di tasti, sbagliata per un dito che tocca Shift a metà
frase.

Ora conta il momento (`src-tauri/src/macos/gesture.rs`). Entro 400 ms dalla
pressione di fn è una combinazione, e annulla. Oltre, il modificatore da solo
non fa niente. Se dietro arriva un tasto vero, quello annulla come prima.

I 400 ms vengono dai dati: 25 annullamenti su 51 stavano entro tre decimi di
secondo, 4 fra tre decimi e un secondo, 22 oltre il secondo.

## I suoni lontani non diventano testo

Un modello di trascrizione a cui arriva quasi silenzio non restituisce niente:
inventa. Whisper scriveva "Grazie.", Scribe durante le prove ha scritto "Che bel
time. Io vado a letto." su un suono lontano nella stanza.

Il controllo sul parlato giudicava la struttura del segnale, non il volume, per
una buona ragione: una voce registrata piano resta una voce. Ma una voce lontana
e una voce davanti al microfono hanno la stessa struttura, e le distingue solo
il livello. Dal log:

| picco della registrazione | cosa era |
| --- | --- |
| 99% delle 3.325 dettature vere | sopra 0,018 |
| la dettatura vera più debole, sottovoce all'una di notte | 0,0101 |
| le nove sotto 0,008 | nessuna era parlato: sette "Grazie.", un "Sì", un "...250, 30..." |

Sotto 0,008 la registrazione viene scartata con "Non ho sentito niente". Restano
fuori due "Grazie." a 0,010 e 0,011, che il livello non distingue da una voce
bassa vera.

## L'audio arriva pulito ai 16 kHz

Il microfono dei Mac lavora a 48 kHz, i modelli a 16. La versione precedente
interpolava linearmente, e con un rapporto di tre esatto questo voleva dire
prendere un campione ogni tre e buttare gli altri, senza filtrare. Tutto quello
che il microfono sentiva fra 8 e 24 kHz si ripiegava dentro la banda della voce:
un tono a 10 kHz usciva come un tono a 6 kHz, a volume pieno.

`src-tauri/src/resample.rs` filtra prima di ridurre. I test lo misurano: da 200
Hz a 6 kHz il segnale passa entro 0,3 dB, da 9 kHz in su esce attenuato di oltre
55 dB, a 48, 44,1 e 96 kHz.

Sul banco di prova, stesso Mac e stesso volume, il fondo della registrazione è
passato da 0,0006 - 0,0007 a 0,0001 - 0,0002, con il picco della voce fermo a
0,040. Le due misure sono di giorni diversi, quindi la parte dovuta al filtro e
quella dovuta alla stanza non si separano con certezza; la direzione è quella
attesa.

## Il testo mentre parli

Con il motore in tempo reale la pill mostra le ultime parole riconosciute,
accanto alla forma d'onda. Serve a una cosa sola: vedere subito se il servizio
sta capendo, invece di scoprirlo al rilascio. Si spegne dalle impostazioni.

Tre scelte, come erano nella 0.3.0:

- si mostra la coda del testo, tagliata a un confine di parola, perché è lì che
  stanno le parole appena dette;
- la larghezza è fissa, perché una pill che si allarga e si stringe a ogni
  parola fa ballare anche il pallino e la forma d'onda;
- una pill larga vicino al bordo dello schermo scivola verso l'interno finché è
  larga, e poi torna. Il punto salvato non cambia. Vale anche per i messaggi
  d'errore, che prima vicino al bordo uscivano tagliati.

Dalla 0.5.0 la seconda e la terza sono cambiate. La parte della pill che si
guarda (la testina) non si sposta più, quindi lo spazio del testo può crescere
con le parole senza far ballare niente; e la pill non scivola più, perché il
testo esce dal lato dove c'è spazio. Vedi `docs/PILL.md`.

## I termini suggeriti dalla cronologia

Nelle impostazioni, accanto ai termini da riconoscere, "Suggerisci" propone i
nomi propri che ricorrono nella cronologia: parole con la maiuscola a metà
frase, almeno tre volte, che in minuscolo non compaiono mai
(`src-tauri/src/keyterms.rs`). I testi non escono dal computer.

Non è un correttore. Propone i nomi che il modello scrive già, compresi quelli
che il motore precedente scriveva male: sulla cronologia vera, accanto a nomi
di persone e di aziende scritti giusti, sono usciti "CloudCode" e "Antropic".
Per questo sono proposte da toccare una per una, e non vengono aggiunte da sole.

## Dove finisce il testo

I 43 ripescaggi fatti entro quindici secondi dicono che il testo non era
arrivato dove serviva, ma non dove fosse andato: il log non registrava
l'applicazione. Ora a ogni incolla scrive `incolla: verso <applicazione>`, e
`tools/rapporto-uso.py` mette in fila le applicazioni in cui il primo incolla è
stato seguito da un ripescaggio. Qui non c'è ancora un rimedio, c'è lo strumento
per capire se serve e dove. Con l'attesa scesa da 0,7 secondi a 0,2 è possibile
che una parte del problema sia già sparita: chi cambiava finestra durante
l'attesa ha molto meno tempo per farlo.

## Verifiche

**Test unitari**, `cargo test --lib`: 60. Fra i nuovi, la regola del gesto come
funzione senza stato, le scadenze e l'identità dell'audio tenuto da parte, il
filtro misurato in decibel, e i due casi veri di suono lontano.

**L'app installata**, `tools/prove.py`: tredici scenari su tredici in un'unica
corsa. I tre nuovi:

| scenario | cosa è successo |
| --- | --- |
| `modificatore` | Shift premuto a due secondi dall'inizio: ignorato, 88 caratteri su 88 |
| `combinazione` | fn e Shift insieme: riconosciuta come combinazione, nessun testo |
| `recupero` | annullata dopo 3,9 secondi di parlato, poi Ctrl+Cmd+V: 74 caratteri recuperati in 697 ms |

**La rete che cade**, con l'app avviata dietro un proxy locale acceso e spento a
comando:

| situazione | cosa è successo |
| --- | --- |
| rete assente al rilascio e dopo | nessun testo, "Senza connessione. ⌃⌘V per riprovare", audio tenuto. Rete riaccesa, Ctrl+Cmd+V: 88 caratteri su 88 |
| rete assente al rilascio, tornata dopo un secondo | il testo è arrivato da solo, 2,9 secondi dopo il rilascio |

**La pill sullo schermo vero**, dalla posizione della finestra: a riposo a
x=1398, dove era stata messa; con il testo, larga 480 a x=984, cioè con il bordo
destro a 1464 su uno schermo largo 1470; tornata a 1398 a fine dettatura, con il
punto salvato invariato. Il disegno è stato controllato in un browser con stati
finti, non guardando la pill vera. Queste misure sono della 0.3.0: dalla 0.5.0
la finestra della pill non cambia più misura (`docs/PILL.md`).

## Cosa non è dimostrato

- **Il testo nella pill visto da una persona.** Disegno e geometria sono
  verificati separatamente, nessuno ha ancora guardato la pill vera mentre
  dettava.
- **Che il filtro migliori le parole riconosciute.** Toglie il ripiegamento, ed
  è misurato. Che questo cambi il testo non lo è: servirebbe lo stesso parlato
  vero registrato a 48 kHz e una trascrizione umana di riferimento.
- **Chi sussurra.** Un picco sotto 0,008 ora viene scartato. In quattro mesi
  nessuna dettatura vera è stata così bassa, ma erano le dettature di una
  persona sola con un microfono solo.
- **Una voce nella stanza.** Quello che il microfono sente mentre fn è premuto
  viene trascritto, anche se non è chi detta: durante le prove una voce lontana
  ha aggiunto parole in coda a due dettature. Il filtro del sottofondo del
  servizio (`filter_background_audio`) è stato provato e non toglie una voce:
  stessa trascrizione con e senza.
- **L'attesa del servizio.** Su 26 dettature di oggi, 24 sono arrivate fra 185 e
  228 ms, due in 0,8 e 1,4 secondi. È il tempo di risposta di ElevenLabs, non
  dell'app.
- **Perché il testo a volte non arriva dove serve.** Vedi sopra: ora si
  registra, tra qualche settimana si saprà.
