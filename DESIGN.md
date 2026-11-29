---
name: Therminal Voice
description: La copia stampata di quello che hai detto.
colors:
  paper: "#f5f6f8"
  paper-2: "#e8eaef"
  field: "#ffffff"
  ink: "#1b1f2c"
  ink-2: "#474d61"
  ink-3: "#5f657a"
  rule: "#bfc4d0"
  edge: "#81879b"
  rail: "#1b1f2c"
  rail-ink: "#eef0f5"
  rail-ink-2: "#a9aec0"
  attention: "#b3134f"
  attention-paper: "#fbe4ec"
  attention-ink: "#7c0c36"
  highlighter: "#ffe264"
  dark-paper: "#151821"
  dark-paper-2: "#1e2230"
  dark-field: "#0f1219"
  dark-ink: "#eceef4"
  dark-ink-2: "#b6bbcb"
  dark-ink-3: "#8f95a9"
  dark-rule: "#373d50"
  dark-edge: "#6e758c"
  dark-rail: "#0e1017"
  dark-attention: "#ff7aa6"
  dark-attention-paper: "#3a1727"
  dark-highlighter: "#ffd94a"
typography:
  title:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 650
    lineHeight: 1.15
    letterSpacing: "-0.02em"
  group:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 650
    letterSpacing: "-0.01em"
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.45
  figure:
    fontFamily: "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"
    fontSize: "0.75rem"
    fontWeight: 600
    fontFeature: "tnum"
  print-label:
    fontFamily: "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"
    fontSize: "0.75rem"
    fontWeight: 600
    letterSpacing: "0.04em"
  pill-figure:
    fontFamily: "ui-monospace, 'SF Mono', Menlo, monospace"
    fontSize: "11px"
    fontFeature: "tnum"
  pill-text:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 500
rounded:
  band: "3px"
  control: "4px"
  pill: "999px"
spacing:
  gutter: "2rem"
  thread: "13.75rem"
  rail: "13rem"
  row: "0.625rem"
  group: "1.75rem"
components:
  nav-item:
    textColor: "{colors.rail-ink-2}"
    rounded: "{rounded.band}"
    height: "1.875rem"
  nav-item-current:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
  button:
    backgroundColor: "{colors.field}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "1.875rem"
    padding: "0 0.75rem"
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
  field:
    backgroundColor: "{colors.field}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0.3125rem 0.5rem"
  attention-band:
    backgroundColor: "{colors.attention-paper}"
    textColor: "{colors.attention-ink}"
    padding: "0.625rem 2rem"
  search-mark:
    backgroundColor: "{colors.highlighter}"
    textColor: "{colors.ink}"
  pill-capsule:
    backgroundColor: "{colors.dark-paper}"
    textColor: "{colors.dark-ink}"
    rounded: "{rounded.pill}"
    height: "18px"
    padding: "0 8px"
  pill-capsule-open:
    backgroundColor: "{colors.dark-paper}"
    textColor: "{colors.dark-ink}"
    rounded: "{rounded.pill}"
    height: "28px"
    padding: "0 12px 0 8px"
---

# Design System: Therminal Voice

## Overview

**Creative North Star: "La copia stampata"**

La finestra di Therminal Voice è la copia stampata di quello che hai detto, non
una centrale di controllo. Il mondo è la stampa termica: carta fredda e
inchiostro blu nero, cifre a larghezza fissa, filetti tratteggiati, puntini di
guida fra un'etichetta e il suo valore, una riga di totali in fondo. In aspetto
scuro carta e inchiostro si scambiano, come una fascia stampata in negativo.

Del mondo si prende poco e sempre le stesse cose: i colori, il carattere delle
cifre, la densità, e una mossa riconoscibile, cioè il rotolo della cronologia
con la striscia del giorno e i totali. La navigazione e i controlli restano
quelli che chiunque usi un Mac conosce già: una colonna a sinistra, righe con
l'etichetta da una parte e il controllo dall'altra. Niente carta finta, niente
bordi strappati, niente caratteri da stampante: sarebbe un travestimento.

È stato scartato, di proposito, il pannello scuro di vetro che c'era prima:
pannelli a fisarmonica, etichette maiuscole sopra ogni titolo, schede di numeri,
sfumature verde acqua e oro.

**Key Characteristics:**

- due valori soli per la superficie, carta e inchiostro, che si invertono;
- un colore riservato a una cosa sola, il rosa di fine rotolo;
- ogni cifra in mono, a larghezza fissa;
- un filo di allineamento comune a tutte le viste;
- nessuna ombra, nessuna sfumatura, nessun effetto vetro.

## Colors

Carta fredda e inchiostro blu nero, più due colori che lavorano: il rosa che
chiede un intervento e il giallo che segna ciò che la ricerca ha trovato.

### Primary

- **Inchiostro termico** (#1b1f2c, in scuro #eceef4): il testo, la colonna di
  navigazione, l'azione principale. Non è nero: è il blu nero della stampa a
  caldo.

### Secondary

- **Rosa di fine rotolo** (#b3134f su carta, #ff7aa6 su inchiostro): compare
  solo quando l'app non può fare il suo lavoro. Fascia in alto, segnale accanto
  alla voce da aprire, parola di stato, messaggio d'errore.

### Tertiary

- **Evidenziatore** (#ffe264, in scuro #ffd94a): lo sfondo del testo che la
  ricerca ha trovato, e della selezione. Il testo sopra resta inchiostro scuro
  in tutti e due gli aspetti.

### Neutral

- **Carta fredda** (#f5f6f8, in scuro #151821): il fondo delle viste. Bianco con
  una punta di blu, mai crema.
- **Carta in ombra** (#e8eaef, in scuro #1e2230): la riga sotto il puntatore.
- **Campo** (#ffffff, in scuro #0f1219): l'interno di campi e pulsanti.
- **Inchiostro leggero** (#474d61, in scuro #b6bbcb): spiegazioni, e le
  dettature più vecchie di una settimana.
- **Inchiostro sbiadito** (#5f657a, in scuro #8f95a9): segnaposto e note. Il
  contrasto più basso che il testo può avere, 5,3 a 1.
- **Filetto** (#bfc4d0, in scuro #373d50): le righe tratteggiate fra i giorni e
  fra i gruppi. Decorativo, non regge il contorno di un controllo.
- **Contorno** (#81879b, in scuro #6e758c): il bordo di campi, pulsanti e
  interruttori. Sta sopra 3 a 1 sulla carta, che al filetto non serve.

### Named Rules

**La regola del rosa.** Il rosa vuol dire "serve un intervento" e non compare
altrove: non su un pulsante che elimina, non sul cursore di testo, non come
decorazione. Se in una schermata c'è del rosa, qualcosa non funziona.

**La regola della forma.** Uno stato si legge dalla forma della stampa prima che
dal colore: pallino pieno o vuoto, parola scritta, passo barrato. Accanto a un
colore c'è sempre una parola.

**La regola dell'inchiostro che sbiadisce.** La carta termica perde colore con
il tempo: le dettature più vecchie di una settimana stampano più chiare. Mai
sotto 7 a 1, perché sono proprio quelle che si vanno a cercare.

## Typography

**Body Font:** San Francisco, il carattere di sistema (con system-ui)
**Label/Mono Font:** SF Mono, il mono di sistema (con Menlo)

**Character:** Un sans di sistema per le parole e un mono di sistema per tutto
ciò che si misura. Nessun carattere viene caricato dalla rete: la finestra si
apre uguale anche senza connessione.

### Hierarchy

- **Title** (650, 1.375rem, 1.15): il nome della vista, uno per schermata.
- **Group** (650, 0.9375rem): il titolo di un gruppo di righe.
- **Body** (400, 0.8125rem, 1.45): etichette, spiegazioni, testo dettato. Il
  testo dettato non supera le 72 battute per riga.
- **Figure** (600, 0.75rem, cifre tabulari, mono): ore, durate, conteggi,
  versione.
- **Print label** (600, 0.75rem, 0.04em, maiuscolo, mono): solo la data che apre
  un giorno e la parola "Totale". Sono dati stampati, non etichette decorative.

### Named Rules

**La regola delle cifre.** Tutto ciò che si misura è in mono a larghezza fissa.
Il mono non si usa per far sembrare tecnica una frase.

**La regola del titolo nudo.** Sopra un titolo non c'è niente: nessuna parolina
maiuscola che lo annunci.

## Layout

Una colonna di navigazione larga 13rem e una vista. Dentro la vista tutto si
appoggia a un filo solo, a 13.75rem dal margine: a sinistra del filo stanno le
etichette e le ore, a destra i controlli e il testo. Il filo è lo stesso nella
cronologia, nelle impostazioni e nelle statistiche.

Il margine della vista è 2rem. Le righe hanno 0.625rem sopra e sotto; fra un
gruppo e il successivo ci sono 1.75rem e un filetto tratteggiato. Le viste
scorrono in verticale dentro la finestra; la colonna e la riga dei totali
restano ferme.

La finestra va da 980 per 680 a qualunque misura più grande. Stringendola, i
pulsanti accanto a un campo vanno a capo sotto il campo; il filo non si sposta.

## Elevation & Depth

Nessuna ombra. La profondità non esiste: è un foglio stampato. Ciò che sta
sopra qualcos'altro lo dice con il colore pieno, come l'intestazione del giorno
che resta in alto mentre l'elenco scorre.

### Named Rules

**La regola del foglio.** Niente ombre, niente sfumature, niente sfocature.
L'unico modo per staccare una cosa dal fondo è la fascia in negativo.

**La regola della testina.** Nella pill la testina non si sposta mai, nemmeno
di un punto, in nessuno stato: tutto quello che compare le si srotola accanto.
È lì che si guarda, e una cosa che si guarda non deve saltare.

**La regola dei clic.** La pill sta sopra tutto e non è di nessuno: non ruba un
clic a quello che ha sotto. Un clic la raggiunge solo se il puntatore le si è
fermato sopra.

## Shapes

Rettangoli appena smussati: 3px per le fasce, 4px per campi e pulsanti. Tondo
pieno solo per l'interruttore e per i pallini di stato. I separatori sono
tratteggiati, come la linea di strappo di uno scontrino; i bordi dei controlli
sono continui.

## Components

### Buttons

- **Shape:** rettangolo con angoli da 4px, alto 1.875rem.
- **Primary:** fascia in negativo, inchiostro pieno con testo color carta. Una
  per vista, al massimo.
- **Default:** fondo campo, contorno, testo inchiostro.
- **Hover / Focus:** il contorno diventa inchiostro e il fondo carta in ombra.
  Il fuoco da tastiera è un anello d'inchiostro da 2px staccato di 2px.
- **Icona sola:** 1.75rem, senza contorno, per le azioni su una riga della
  cronologia. Ha sempre un nome per chi usa la tastiera o un lettore di schermo.

### Chips

- **Style:** contorno tratteggiato, testo inchiostro, il conteggio in mono.
- **State:** al passaggio il contorno diventa continuo. Una proposta toccata
  entra nella lista e sparisce.

### Inputs / Fields

- **Style:** fondo campo, contorno da 1px, angoli da 4px. Le chiavi sono in
  mono.
- **Focus:** anello d'inchiostro.
- **Error:** il messaggio sotto il campo, in rosa, dice cosa è successo.

### Navigation

- **Style:** voci alte 1.875rem sulla colonna d'inchiostro, icona e parola.
- **Current:** fascia color carta con testo inchiostro, il negativo della
  colonna.
- **Attention:** un pallino rosa a destra della voce in cui si sistema ciò che
  manca.

### Il rotolo

La cronologia. Ogni giorno si apre con la data in mono maiuscolo e, a destra
del filo, la striscia del giorno: una barra per dettatura, nel punto della
giornata in cui è stata fatta, alta quanto è durata. Ogni dettatura ha sempre
le stesse cose negli stessi posti: ora, durata e parole a sinistra del filo, il
testo a destra, le azioni in fondo alla riga. In fondo alla vista, ferma, la
riga dei totali con i puntini di guida.

Una dettatura che arriva mentre la finestra è aperta si stampa: scende dal
bordo in 420 millisecondi. È l'unico movimento della finestra.

### La fascia di attenzione

Compare in cima alla vista quando l'app non può dettare. Una frase che dice
cosa manca e cosa comporta, e un pulsante che porta dove si sistema.

### La pill

L'unica parte dell'app che sta sempre a schermo, sopra le altre applicazioni.
È lo stesso inchiostro della finestra in aspetto scuro, con la stessa carta per
il testo e lo stesso rosa per "serve un intervento": non ha altri colori.
Resta scura anche quando il sistema è in aspetto chiaro, perché non sa cosa ha
sotto. Le misure sono in punti e non in rem: il lato nativo deve sapere al
punto dove sta.

Ha due parti.

**La testina** è una capsula di 44 per 18 punti e non si sposta mai. A riposo
contiene sette puntini in fila, gli stessi puntini di guida della finestra;
quando si parla i puntini diventano la voce: la barra al centro è la voce di
adesso, ogni passo verso l'esterno la voce di 46 millisecondi prima. Al posto
dei puntini può comparire una cosa sola: un pallino (rosa se serve un
intervento, chiaro per una nota) oppure la spunta, disegnata, di una dettatura
riuscita.

**Il nastro** è tutto il resto, e si srotola accanto alla testina: il tempo in
mono, le ultime parole riconosciute, un messaggio, i tasti da premere. Si
srotola verso destra; verso sinistra solo se a destra non ci starebbe nello
schermo. Mentre si parla si allunga con le parole e non rientra mai a metà
frase.

| stato | testina | nastro |
| --- | --- | --- |
| pronta | sette puntini, attenuata | chiuso |
| non pronta | pallino rosa che respira | chiuso |
| in ascolto | la voce | tempo, poi le parole |
| al lavoro | un'onda che scorre | chiuso |
| fatto | la spunta | chiuso |
| errore | pallino rosa | motivo, poi i tasti e cosa fanno |
| nota | pallino chiaro | la frase, con i tasti se servono |
| pronta, con una dettatura da recuperare | pallino rosa, o i puntini se era stata annullata | solo i tasti |

Dopo il rilascio la capsula si richiude una volta sola e torna alla misura di
riposo: lavoro, spunta e riposo cambiano solo quello che c'è nella testina.

La capsula aperta è alta 28 punti. I tasti si scrivono come li scrive macOS nei
menu (⌃⌘V) e non si accorciano mai: se manca spazio si stringe il motivo, non
il rimedio. Un messaggio resta a schermo secondo la sua lunghezza: un secondo e
mezzo per accorgersene, poi 55 millisecondi a carattere, fra 2,6 e 7 secondi.

La finestra che la ospita è una tela trasparente di 484 per 44 punti che non
cambia mai misura e lascia passare i clic. Diventa afferrabile solo mentre il
puntatore sta sulla capsula.

## Do's and Don'ts

### Do:

- **Do** usare il mono per ogni cifra: ore, durate, conteggi.
- **Do** appoggiare etichette e valori al filo a 13.75rem, in ogni vista nuova.
- **Do** scrivere accanto a ogni stato la parola che lo dice.
- **Do** separare con un filetto tratteggiato, e bordare con un contorno
  continuo.
- **Do** usare i puntini di guida quando un'etichetta e il suo valore stanno ai
  due capi di una riga larga.
- **Do** tenere ferma la testina della pill e far crescere solo il nastro, dal
  lato dove c'è spazio.

### Don't:

- **Don't** usare il rosa per decorare o per un'azione: è il segnale che serve
  un intervento.
- **Don't** mettere ombre, sfumature o effetti vetro.
- **Don't** mettere una parolina maiuscola sopra un titolo.
- **Don't** mostrare numeri in schede affiancate: i numeri vanno in righe, con
  la loro etichetta.
- **Don't** imitare la carta: niente trama, niente bordi strappati, niente
  caratteri da stampante.
- **Don't** mostrare un controllo che non ha effetto.
- **Don't** dare alla pill un colore in più: inchiostro, carta e rosa. Niente
  ambra per "in ascolto", niente verde per "fatto": lo dicono la voce che si
  muove e la spunta.
- **Don't** cambiare misura o posto alla finestra della pill per seguire quello
  che mostra: il movimento sta nella pagina.
