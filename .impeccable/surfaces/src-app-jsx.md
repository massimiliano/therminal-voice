---
version: 1
slug: "src-app-jsx"
primary_target: "src/App.jsx"
related_targets: []
---

# Finestra delle impostazioni

Scope: la finestra delle impostazioni di Therminal Voice (`src/App.jsx` e le sue viste) e, per coerenza di stati e parole, la pill e il menu della barra.
Mode: Operate.

## Chi, cosa, quando

Chi detta apre questa finestra di rado e per mezzo minuto, fra due lavori, di solito con il Mac in aspetto scuro e spesso la sera. Ci viene per quattro cose: ritrovare e copiare una frase dettata prima, aggiungere un nome che il modello sbaglia, sistemare una chiave o un permesso, capire perché qualcosa non ha funzionato. Segue l'aspetto del sistema, chiaro o scuro.

Deve restare: ogni funzione che oggi funziona davvero, italiano e inglese, la finestra da 1120 per 760 con minimo 980 per 680. Deve sparire: ogni controllo che su Mac non ha effetto (registrazione delle scorciatoie, gesti alternativi, scelta del microfono, riquadro di debug). Deve cominciare a funzionare: il pulsante Copia della cronologia.

Un risultato curato sarebbe sbagliato se sembrasse un pannello di controllo: schede di numeri, etichette sopra i titoli, vetro e sfumature.

## Direction contract

THESIS: Questa finestra è la copia stampata di quello che hai detto, non una centrale di controllo. Rifiuta la pagina unica di pannelli a fisarmonica e le schede di metriche del pannello scuro di vetro che c'era prima.

OWN-WORLD: Stampa termica. Bianco freddo di carta e inchiostro blu nero, invertiti in aspetto scuro. Fasce stampate in negativo per la voce selezionata e per l'azione principale. Filetti tratteggiati fra i giorni, puntini di guida fra etichetta e valore. Sans di sistema per le parole, mono di sistema per ogni cifra. Giallo evidenziatore per quello che la ricerca ha trovato. Rosa di fine rotolo solo dove serve un intervento.

STORY: Apri, vedi subito se l'app è pronta, ritrovi la frase di un'ora fa, la copi, chiudi. Ogni tanto aggiungi un nome o sistemi una chiave.

FIRST VIEWPORT: A sinistra una colonna color inchiostro larga 208 punti: nome dell'app, cinque destinazioni, in fondo la riga di stato. A destra la Cronologia: campo di ricerca in alto, poi il rotolo, con l'intestazione del giorno, ora e durata in mono nella colonna di sinistra, il testo, le azioni che compaiono su riga attiva. Sopra il rotolo la striscia del giorno, una barra per dettatura. In fondo, fissa, la riga dei totali.

FORM: scontrino termico, quinto di sette candidati ordinati per vicinanza; seed:d06ca1bc0ce4a1f5

Raises, ciascuno dal sistema che questa direzione ha battuto:
- dalla pagina di consultazione a binario centrale: un solo filo di allineamento, comune a tutte le viste, a cui si appoggiano etichette e valori;
- dalla carta da orientamento: un colore riservato a una cosa sola. Il rosa vuol dire "serve un intervento" e non compare altrove;
- dalla copertina della cassetta: il peso dell'inchiostro porta l'età. Le dettature più vecchie stampano più chiare;
- dalla lastra a righe di emissione: lo stato si legge dalla forma della stampa, piena, tratteggiata o barrata, non dal colore;
- dal catalogo di personaggi: ogni voce della cronologia ha gli stessi elementi negli stessi posti.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Aperto

- La mappa della metropolitana (sfidante rimasta competitiva) disegnerebbe bene la catena dei motori e delle riserve. Non è stata scelta: resta un'alternativa da valutare se questa direzione non convince.
- Il menu della barra e i messaggi della pill sono scritti nel lato nativo solo in italiano.
