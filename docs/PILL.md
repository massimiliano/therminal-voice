# La pill

La pill è l'unica parte dell'app che sta sempre a schermo: è quello che si
guarda cento volte al giorno. La 0.4.0 aveva ridisegnato la finestra; la 0.5.0
si occupa di lei. Questo documento dice cosa non andava, cosa è cambiato e
perché, e cosa è stato verificato.

Come è fatta (misure, stati, regole) sta in `DESIGN.md`, alla voce "La pill".

## Cosa non andava

Le misure sono prese sullo schermo dove l'app viene usata tutti i giorni: 1470
punti di larghezza, pill lasciata nell'angolo in basso a destra.

**Finiva fuori dallo schermo.** La finestra della pill era centrata sul punto
salvato e cresceva dal centro. Il punto si poteva portare fino a 24 punti dal
bordo, ma la pill a riposo era larga 93: 23 punti stavano oltre il bordo. In
ascolto diventava larga 129 e ne uscivano 40, cioè il tempo trascorso; a
dettatura finita ne uscivano 29, cioè la parola "Fatto". Solo le misure oltre
i 220 punti venivano riportate dentro, scivolando di lato e poi tornando
indietro.

**A riposo era larga il doppio del suo contenuto.** Un pallino e cinque
puntini occupano 42 punti; la pill ne misurava 93. Il resto erano gli spazi
fissi fra pezzi chiusi (tempo, parole, messaggio), che restavano anche quando
i pezzi non c'erano, tutti da un lato: il contenuto non stava al centro.

**Cinque cambi di misura a ogni dettatura.** La finestra passava da 96 punti a
208 alla pressione di fn, a 480 alla prima parola, a 152 al rilascio, a 132
per "Fatto", di nuovo a 96. Ogni cambio era un ridimensionamento della
finestra coordinato a mano con un'animazione che viaggia in un altro processo,
e ogni cambio spostava anche quello che si stava guardando: all'arrivo del
testo la forma d'onda saltava di 145 punti.

**Sugli sfondi scuri quasi non si vedeva.** L'intera pill a riposo aveva
un'opacità del 42%: su un fondo scuro restavano un bordo al 4% e un pallino al
23%. C'era anche una sfocatura dello sfondo che dentro una finestra trasparente
non ha niente da sfocare.

**Due colori per tre significati.** L'ambra voleva dire sia "sto registrando"
sia "non sono pronta"; il rosa, nella finestra, vuol dire "serve un
intervento", ma nella pill compariva solo per gli errori.

**Il rimedio era la prima cosa a sparire.** Il messaggio d'errore era una frase
sola, "motivo. ⌃⌘V per riprovare", tagliata con i puntini se non ci stava: e
quello che veniva tagliato era la fine, cioè il rimedio. Durava 2,6 secondi
qualunque fosse la lunghezza. Passati quelli, niente diceva più che l'audio era
ancora lì: resta mezz'ora, ma bisognava saperlo.

**Le barre si muovevano in blocco.** Cinque barre, tutte con lo stesso livello
moltiplicato per un peso fisso: un'unica macchia che pulsa.

**Non rispondeva a niente.** Si poteva solo trascinare. Con il pallino della
"non pronta" acceso non c'era modo di sapere cosa mancasse senza andare nella
barra dei menu.

**All'avvio poteva non sapere il suo stato.** Lo stato veniva pubblicato una
volta, spesso prima che la pagina della pill avesse finito di caricarsi. Se
l'app partiva senza un permesso, la pill poteva restare a dire "pronta".

Dal codice, non misurati dal vivo: con due schermi il punto salvato veniva
confrontato con lo schermo sotto il cursore, quindi una pill lasciata sul
secondo schermo veniva tirata sul primo; se scrivere negli appunti falliva,
l'audio veniva buttato lo stesso e il messaggio diceva che il testo era rimasto
negli appunti; due messaggi mostrati all'utente avevano una "e" senza accento.

## Cosa è cambiato

**Una testina che non si sposta, un nastro che si srotola.** La capsula a
riposo, 44 punti per 18, è la testina: sette puntini in fila. Resta esattamente
dove la si è messa, in ogni stato. Tutto il resto (tempo, parole, messaggi) è
il nastro, e si srotola accanto: verso destra, oppure verso sinistra quando a
destra non ci starebbe nello schermo. Il verso si decide sulla larghezza
massima, quindi non cambia fra una fase e l'altra. Sullo schermo di cui sopra
la testina sta a 1442 e il nastro va a sinistra.

**La finestra non cambia più misura.** È una tela trasparente di 484 punti per
44, sempre quella. Aprirsi, srotolare, richiudersi sono tutti movimenti della
pagina, in CSS. Dopo il rilascio la capsula si richiude una volta sola: lavoro,
spunta e riposo hanno la stessa misura.

**I clic passano.** Una tela larga quasi cinquecento punti sopra tutte le
finestre sarebbe una striscia di schermo morta, quindi ignora il mouse. Un
filo guarda dove sta il puntatore (quattro volte al secondo da lontano, venti
da vicino, senza passare dal thread principale) e la rende afferrabile solo
mentre il puntatore sta sulla capsula. Prima la finestra più piccola, a riposo,
intercettava comunque 96 punti per 44; ora niente.

**Il nastro si allunga con le parole.** Lo spazio del testo non è più largo
fisso: cresce a passi di otto punti con quello che viene riconosciuto, fino a
270, e durante una dettatura non rientra mai. Con la testina ferma, quello che
si muove è solo l'estremità lontana.

**La voce nasce al centro.** Sette barre: quella al centro è la voce di adesso,
ogni passo verso l'esterno la voce di 46 millisecondi prima. Una sillaba si
allarga verso i bordi invece di far pulsare tutto insieme, e ogni barra dice
una cosa vera. Sotto il rumore di fondo le barre restano puntini.

**Tre colori.** Inchiostro, carta, rosa. Il rosa vuol dire "serve un
intervento", come nella finestra: non pronta, errore, dettatura da recuperare.
In ascolto non c'è un colore, c'è la voce che si muove; "fatto" è una spunta
disegnata.

**Il rimedio non si accorcia più.** Il messaggio ha due parti: il motivo, che
si stringe se serve, e i tasti con quello che fanno ("⌃⌘V riprova"), che
restano interi. Dura secondo la lunghezza, fra 2,6 e 7 secondi.

**A riposo dice se c'è qualcosa da recuperare.** Finché l'audio di una
dettatura fallita è ancora da parte, la pill a riposo mostra un pallino rosa e
i tasti ⌃⌘V. Per una dettatura annullata, i tasti senza il rosa, per il minuto
e mezzo in cui si può riprendere.

**Risponde ai clic.** Con il pallino rosa basta un clic: apre la finestra se
l'app non è pronta, oppure recupera la dettatura in sospeso, come ⌃⌘V. Senza
pallino serve un doppio clic per aprire la finestra: la pill sta sopra tutto, e
un clic finito lì per sbaglio non deve far comparire una finestra davanti al
lavoro. Con il puntatore sopra, la pill si accende.

**Chiede lo stato quando è pronta ad ascoltarlo.** La pagina, appena ha
registrato l'ascolto, chiede al lato nativo lo stato corrente. Finché non lo
riceve non si mostra, per non comparire da un lato della tela e saltare
dall'altro.

Corretti anche i difetti letti nel codice: lo schermo è quello che contiene
il punto salvato, non quello sotto il cursore; se gli appunti non si scrivono
l'audio resta da parte; gli accenti.

## Cosa è stato verificato

La 0.5.0 installata ha passato 18 scenari su 18 il 29/11/2026: i 13 di prima
più i cinque scritti per la pill.

**Sull'app installata**, con `tools/prove.py`:

| prova | cosa dimostra |
| --- | --- |
| `schermo` | la finestra misura 484 per 44 a riposo, in ascolto, con il testo, appena finito e tornata a riposo, sempre nello stesso posto; testina e tela stanno nello schermo |
| `passanti` | un clic sulla tela trasparente arriva a una finestra messa sotto apposta; un clic sulla testina no |
| `doppio-clic` | un clic a riposo non fa niente, due aprono la finestra |
| `trascina` | trascinata al centro dello schermo resta lì e il nastro passa a destra; riportata indietro torna a 1442, 821 e il nastro torna a sinistra |
| `stato` | la pill vera dichiara "Pronta", "In ascolto", "Annullata" con il rimedio, poi "Pronta" con la dettatura da recuperare, e dopo il recupero di nuovo solo "Pronta" |

Lo stato si legge dalla riga con cui la pill si descrive ai lettori di schermo
(`tools/leggi --pill`): è quello che la pagina ha ricevuto, non quello che il
lato nativo ha spedito.

**Nel browser di sviluppo**, con un lato nativo finto: ogni stato su fondo
chiaro, scuro e colorato, nei due versi. La testina sta nello stesso punto in
tutti gli stati e a ogni istante di ogni transizione
(campionate a 0, 40, 80, 120, 160, 200, 240 e 400 millisecondi). La forma
d'onda è stata fatta avanzare un fotogramma alla volta con una voce finta: la
sillaba sale prima al centro e raggiunge i bordi uno o due decimi di secondo
dopo.

**Con i test**, 69 in tutto: il punto riportato nello schermo, il verso del
nastro, la testina che cade sul punto salvato nei due versi, lo schermo scelto
con due monitor, la durata dei messaggi, la domanda "c'è qualcosa da
recuperare" che non consuma l'audio.

La prova `stato` ha trovato un difetto della prima versione: la pagina chiedeva
lo stato prima che l'ascolto fosse attivo, e la risposta andava persa. La pill
restava dal lato sbagliato della tela fino alla prima dettatura.

## Cosa non è dimostrato

- **Come appare sullo schermo vero.** Nessuno l'ha ancora guardata: una cattura
  dello schermo fa comparire un avviso di sistema, e qui non se ne fanno.
  Colori e proporzioni sono stati visti nel browser di sviluppo, che non è la
  stessa cosa di una finestra trasparente sopra un'altra applicazione.
- **Che il movimento sia fluido a occhio.** Le transizioni sono state misurate
  a istanti fissi, non guardate scorrere.
- **Il messaggio d'errore con il rimedio, dal vivo.** Serve una rete che cade.
  È verificato nel browser e nei test, e la stessa strada è provata dal vivo
  per l'annullamento.
- **Due schermi.** La scelta dello schermo è provata con i test, non con un
  secondo monitor collegato.
- **Quanto pesa il filo del puntatore.** Sono due chiamate di sistema ogni 250
  millisecondi da lontano; il consumo non è stato misurato.
- **Che piaccia.** La direzione è stata scelta senza chiedere.
