#!/usr/bin/env python3
"""Banco di prova per Therminal Voice.

Pilota l'app come farebbe una persona e controlla quello che una persona
vedrebbe: il testo che arriva davvero nel campo, la pill davvero presente
sullo schermo, gli appunti davvero intatti. Non si fida dei log per decidere
se una prova e passata, li usa solo per raccontare cosa e successo.

Uso:  python3 prove.py [nome-scenario ...]
      senza argomenti esegue tutti gli scenari.
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

QUI = Path(__file__).resolve().parent
APP = Path("/Applications/Therminal Voice.app")
BINARIO = APP / "Contents/MacOS/therminal-voice"
LOG = Path.home() / "Library/Logs/com.therminal.voice/therminal-voice-debug.log"
BERSAGLIO_OUT = Path("/tmp/bersaglio.txt")
AUDIO = [QUI / "prova1.aiff", QUI / "prova2.aiff"]

# Una dettatura piu lunga del segmento che il tempo reale puo tenere aperto.
# Le pause fra una frase e l'altra sono dove l'app puo confermare a meta.
AUDIO_LUNGO = QUI / "prova-lunga.aiff"
FRASI_LUNGHE = [
    "Apri il file di configurazione e controlla che la chiave sia quella giusta.",
    "Poi rifai la build firmata e installala nella cartella delle applicazioni.",
    "Scrivi a Massimiliano che il rilascio è andato bene e che domani sistemiamo il dominio.",
    "Controlla se le modifiche sono state salvate e apri una richiesta di revisione.",
    "Ricordati di aggiornare la documentazione con le misure che abbiamo fatto oggi.",
    "Alla fine riavvia l'applicazione e verifica che la dettatura funzioni come prima.",
]

VERDE = "\033[32m"; ROSSO = "\033[31m"; GIALLO = "\033[33m"; GRIGIO = "\033[90m"; FINE = "\033[0m"


# ----------------------------------------------------------------- utilita

def sh(cmd, **kw):
    return subprocess.run(cmd, shell=True, capture_output=True, text=True, **kw)


def tasti(sottocomando, *argomenti):
    subprocess.run([str(QUI / "tasti"), sottocomando, *[str(a) for a in argomenti]], check=False)


SOTTO_OUT = Path("/tmp/sotto.txt")

# Da dove comincia nel log la corsa di adesso: lo fissa `prepara`.
AVVIO_LOG = 0


def log_lunghezza():
    try:
        return LOG.stat().st_size
    except FileNotFoundError:
        return 0


def log_da(offset):
    try:
        with open(LOG, "r", errors="replace") as f:
            f.seek(offset)
            return f.read()
    except FileNotFoundError:
        return ""


def pill_a_schermo():
    """Vera solo se il window server elenca la finestra della pill fra quelle
    visibili. È l'unico controllo che vale: il log può dire che l'abbiamo
    mostrata mentre lo schermo resta vuoto, ed è successo davvero.

    Riconosce la pill dal livello della finestra, non dalla misura e non dal
    nome. La misura cambia quando la pill si stringe attorno al contenuto, e
    il nome dalla 0.4.0 è lo stesso della finestra principale ("Therminal
    Voice"): contare anche quella farebbe passare per "pill presente" una
    schermata che non c'entra niente. La pill è un pannello flottante sopra le
    finestre normali (livello 25), la finestra principale sta al livello 0."""
    out = sh(f'"{QUI}/winck"').stdout
    for riga in out.splitlines():
        if "owner=Therminal" not in riga:
            continue
        trovato = re.search(r"layer=(-?\d+)", riga)
        if trovato and int(trovato.group(1)) > 0:
            return True
    return False


def finestra_pill():
    """I limiti della finestra della pill come li riporta il window server:
    (x, y, larghezza, altezza), oppure None se non è a schermo."""
    out = sh(f'"{QUI}/winck"').stdout
    for riga in out.splitlines():
        if "owner=Therminal" not in riga:
            continue
        livello = re.search(r"layer=(-?\d+)", riga)
        if not (livello and int(livello.group(1)) > 0):
            continue
        valori = dict(re.findall(r'"(X|Y|Width|Height)": (-?[\d.]+)', riga))
        if len(valori) == 4:
            return tuple(float(valori[k]) for k in ("X", "Y", "Width", "Height"))
    return None


def schermo():
    """Larghezza e altezza dello schermo principale, in punti."""
    out = sh("""osascript -e 'tell application "Finder" to get bounds of window of desktop'""").stdout
    numeri = [float(n) for n in re.findall(r"-?\d+", out)]
    return (numeri[2], numeri[3]) if len(numeri) == 4 else None


def testina():
    """Dove sta la testina della pill e da che parte va il nastro: lo dice
    l'app nel log, alla nascita e dopo ogni spostamento."""
    trovate = re.findall(
        r"(?:testina a|pill: spostata a) (-?\d+), (-?\d+), nastro verso (\w+)",
        log_da(AVVIO_LOG),
    )
    if not trovate:
        return None
    x, y, verso = trovate[-1]
    return float(x), float(y), verso


def puntatore():
    dove = sh(f'"{QUI}/tasti" dove').stdout.split()
    return (dove[0], dove[1]) if len(dove) == 2 else None


def stato_pill():
    """La riga con cui la pill vera si descrive in questo momento."""
    return sh(f'"{QUI}/leggi" --pill').stdout.strip()


def leggi_bersaglio():
    try:
        return BERSAGLIO_OUT.read_text()
    except FileNotFoundError:
        return ""


def appunti():
    return sh("pbpaste").stdout


def svuota_bersaglio():
    """Seleziona tutto e cancella nel campo del bersaglio."""
    sh("""osascript -e 'tell application "System Events" to keystroke "a" using command down'""")
    time.sleep(0.15)
    sh("""osascript -e 'tell application "System Events" to key code 51'""")
    time.sleep(0.25)


def porta_avanti_bersaglio():
    sh("""osascript -e 'tell application "System Events" to set frontmost of """
       """(first process whose unix id is (do shell script "pgrep -n bersaglio") as integer) to true'""")
    time.sleep(0.4)


def detta(audio, tenuta_extra=0.6):
    """Un gesto di dettatura completo: fn giu, audio riprodotto dagli
    altoparlanti perche il microfono lo senta, fn su."""
    tasti("fndown")
    time.sleep(0.25)
    subprocess.run(["afplay", str(audio)], check=False)
    time.sleep(tenuta_extra)
    tasti("fnup")


def attendi_testo(atteso_non_vuoto=True, timeout=25):
    """Aspetta che il bersaglio cambi. Ritorna il testo trovato."""
    inizio = time.time()
    while time.time() - inizio < timeout:
        testo = leggi_bersaglio().strip()
        if bool(testo) == atteso_non_vuoto:
            if not atteso_non_vuoto:
                time.sleep(1)  # margine perche un ritardatario si manifesti
                return leggi_bersaglio().strip()
            return testo
        time.sleep(0.3)
    return leggi_bersaglio().strip()


# ----------------------------------------------------------------- scenari

def scenario_dettatura_singola():
    """Il caso base: parlo, il testo arriva nel campo."""
    svuota_bersaglio()
    detta(AUDIO[0])
    testo = attendi_testo()
    if len(testo) < 15:
        return False, f"testo assente o troncato: {testo!r}"
    return True, f"{len(testo)} caratteri inseriti"


def scenario_dettature_consecutive(quante=4):
    """Il guasto storico: funzionava la prima volta e si bloccava dopo."""
    riusciti = 0
    dettagli = []
    for i in range(quante):
        svuota_bersaglio()
        detta(AUDIO[i % len(AUDIO)])
        testo = attendi_testo()
        if len(testo) >= 15:
            riusciti += 1
        else:
            dettagli.append(f"giro {i+1}: {testo!r}")
        time.sleep(1.0)
    if riusciti == quante:
        return True, f"{riusciti}/{quante}"
    return False, f"{riusciti}/{quante} riusciti. " + "; ".join(dettagli)


def scenario_dopo_un_errore():
    """Una dettatura muta produce un errore. Quella dopo non deve risentirne:
    era il difetto in cui il timer dell'errore troncava la successiva."""
    svuota_bersaglio()
    # Gesto senza audio: nessun parlato, l'app deve rifiutare.
    tasti("fndown"); time.sleep(2.5); tasti("fnup")
    time.sleep(3.5)
    if leggi_bersaglio().strip():
        return False, "una registrazione muta ha comunque inserito del testo"

    svuota_bersaglio()
    detta(AUDIO[0])
    testo = attendi_testo()
    if len(testo) < 15:
        return False, f"la dettatura dopo l'errore non ha inserito: {testo!r}"
    return True, f"errore assorbito, poi {len(testo)} caratteri"


def scenario_tocco_accidentale():
    """Un tocco brevissimo non e una dettatura: niente testo, niente errore."""
    svuota_bersaglio()
    tasti("fndown"); time.sleep(0.08); tasti("fnup")
    time.sleep(3)
    testo = leggi_bersaglio().strip()
    if testo:
        return False, f"un tocco ha inserito del testo: {testo!r}"
    return True, "nessun inserimento, come previsto"


def scenario_rimbalzo_del_tasto():
    """Il dito si allenta un istante a meta frase. La dettatura non deve
    spezzarsi: e il motivo del rilascio differito."""
    svuota_bersaglio()
    tasti("fndown")
    time.sleep(0.25)
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(0.8)
    # Su e giu dentro un processo solo, a 25 ms: con due lanci separati la
    # distanza la decideva il tempo di avvio del secondo, e superava il periodo
    # di grazia. La prova passava lo stesso, perche bastavano quindici
    # caratteri, mentre la frase arrivava spezzata in due.
    tasti("fnbounce")
    proc.wait()
    time.sleep(0.6)
    tasti("fnup")
    testo = attendi_testo()
    time.sleep(1.5)  # una seconda meta, se la dettatura si e spezzata, arriva qui
    testo = leggi_bersaglio().strip()
    # La frase intera, non un pezzo: una dettatura spezzata dal rimbalzo lascia
    # comunque del testo, ed e proprio il caso che questa prova deve vedere.
    if len(testo) < 60:
        return False, f"il rimbalzo ha spezzato la dettatura: {testo!r}"
    return True, f"dettatura integra, {len(testo)} caratteri"


def scenario_dettatura_lunga():
    """Quaranta secondi di fila. Oltre i ventisei il tempo reale non puo tenere
    tutto in un segmento solo: o conferma a una pausa di fine frase, o passa
    alla trascrizione intera. In tutti e due i casi il testo deve arrivare
    completo: il guasto da cui guardarsi e una dettatura lunga che torna monca."""
    if not AUDIO_LUNGO.exists():
        return False, "manca prova-lunga.aiff: si genera come scritto nel README"

    svuota_bersaglio()
    inizio = log_lunghezza()
    detta(AUDIO_LUNGO)
    attendi_testo(timeout=45)
    time.sleep(1.5)
    testo = leggi_bersaglio().strip()

    attese = sum(len(frase.split()) for frase in FRASI_LUNGHE)
    trovate = len(testo.split())
    via = re.search(r"trascritto in (\d+) ms con ([^,]+)", log_da(inizio))
    come = f"{via.group(1)} ms con {via.group(2)}" if via else "strada non trovata nel log"

    if trovate < attese * 0.9:
        return False, f"testo incompleto: {trovate} parole su {attese} ({come})"
    # L'inizio e la fine, non solo la quantita: il difetto del servizio oltre i
    # trenta secondi restituisce l'inizio e perde il resto.
    if "configurazione" not in testo or "riavvia" not in testo.lower():
        return False, f"mancano l'inizio o la fine: {testo[:60]!r} ... {testo[-60:]!r}"
    return True, f"{trovate} parole su {attese}, {come}"


def scenario_annullamento():
    """fn insieme a un altro tasto e una combinazione, non una dettatura: il
    gesto va abbandonato e quello che e stato detto fin li non deve comparire.
    Con il tempo reale c'e una sessione aperta verso il servizio che ha gia
    ricevuto l'audio: deve essere chiusa senza che il suo testo arrivi."""
    sentinella = "ANNULLATA-7"
    svuota_bersaglio()
    subprocess.run("pbcopy", input=sentinella, text=True, shell=True)
    inizio = log_lunghezza()

    tasti("fndown")
    time.sleep(0.25)
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(2.5)
    tasti("cmdv-con-fn")   # un tasto premuto mentre fn e ancora giu
    proc.wait()
    tasti("fnup")
    time.sleep(4)

    testo = leggi_bersaglio().strip()
    registro = log_da(inizio)

    if "dettatura annullata" not in registro:
        return False, "il log non mostra l'annullamento"
    # Il Cmd+V sintetico puo incollare la sentinella oppure no, a seconda di
    # come il campo legge un comando con fn nei flag. Non e quello che si
    # misura: conta che della frase dettata non sia arrivato niente.
    if testo not in ("", sentinella):
        return False, f"dopo l'annullamento e arrivato del testo: {testo!r}"
    return True, "gesto abbandonato, nessun testo inserito"


def scenario_modificatore_sfiorato():
    """Un dito tocca Shift mentre si sta dettando. Prima bastava questo per
    perdere tutto: dal log di quattro mesi, 22 dettature annullate cosi dopo piu
    di un secondo di parlato. Ora il modificatore da solo non fa niente, e la
    frase arriva intera."""
    svuota_bersaglio()
    inizio = log_lunghezza()

    tasti("fndown")
    time.sleep(0.25)
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(2.0)
    tasti("fnshift")       # Shift arriva a dettatura avviata
    time.sleep(0.2)
    tasti("fndown")        # e viene lasciato: resta solo fn
    proc.wait()
    time.sleep(0.6)
    tasti("fnup")
    attendi_testo()
    time.sleep(1.5)
    testo = leggi_bersaglio().strip()
    registro = log_da(inizio)

    if "dettatura annullata" in registro:
        return False, "un modificatore a meta frase ha annullato la dettatura"
    if len(testo) < 60:
        return False, f"la frase non e arrivata intera: {testo!r}"
    return True, f"modificatore ignorato, {len(testo)} caratteri"


def scenario_combinazione_di_tasti():
    """fn e un altro modificatore premuti insieme sono una combinazione di
    sistema, non una dettatura: la regola nuova non deve averla cambiata."""
    svuota_bersaglio()
    inizio = log_lunghezza()

    tasti("fndown")
    tasti("fnshift")       # subito, entro la finestra della combinazione
    time.sleep(1.5)
    tasti("fnup")
    time.sleep(3)

    testo = leggi_bersaglio().strip()
    registro = log_da(inizio)

    if "fn con un altro modificatore" not in registro:
        return False, "la combinazione non e stata riconosciuta"
    if testo:
        return False, f"una combinazione di tasti ha inserito del testo: {testo!r}"
    return True, "riconosciuta come combinazione, niente dettatura"


def scenario_recupero_dopo_annullamento():
    """Una dettatura annullata per sbaglio dopo qualche secondo di parlato non
    e persa: l'audio resta da parte, e la scorciatoia che riprende l'ultima
    dettatura lo trascrive."""
    svuota_bersaglio()
    subprocess.run("pbcopy", input="", text=True, shell=True)
    inizio = log_lunghezza()

    tasti("fndown")
    time.sleep(0.25)
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(3.5)
    tasti("cmdv-con-fn")   # un tasto premuto con fn giu: annulla
    proc.wait()
    tasti("fnup")
    time.sleep(3.5)        # la pill mostra come recuperarla, poi torna a riposo

    if leggi_bersaglio().strip():
        return False, f"l'annullamento ha inserito del testo: {leggi_bersaglio().strip()!r}"
    if "audio tenuto da parte" not in log_da(inizio):
        return False, "l'audio della dettatura annullata non e stato tenuto"

    tasti("ripesca")
    testo = attendi_testo(timeout=20)
    registro = log_da(inizio)

    if "riprovo la dettatura rimasta in sospeso" not in registro:
        return False, "la scorciatoia non ha ripreso l'audio in sospeso"
    # Erano passati tre secondi e mezzo della frase: ne deve tornare l'inizio.
    if "test" not in testo.lower():
        return False, f"il testo recuperato non e quello dettato: {testo!r}"
    return True, f"recuperati {len(testo)} caratteri da una dettatura annullata"


def scenario_pill_visibile():
    """La pill deve stare a schermo sempre, non solo mentre si parla.

    E cambiata rispetto alla prima versione, dove questa prova pretendeva
    l'opposto. Nascondere la pill a riposo sembrava discreto, e invece toglieva
    l'unica cosa che l'utente puo guardare per sapere se l'app e viva: senza,
    "in funzione" e "morta" hanno esattamente lo stesso aspetto. Ora resta,
    minima e attenuata, e si espande quando serve.

    Il controllo passa dal window server per la presenza, e dal log per le fasi:
    la finestra ospite non cambia misura fra riposo e registrazione, e la pill
    dentro cresce via CSS, quindi la geometria da sola non distingue i due stati.
    """
    inizio = log_lunghezza()

    a_riposo_prima = pill_a_schermo()

    tasti("fndown")
    time.sleep(0.6)
    durante = pill_a_schermo()
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    proc.wait()
    time.sleep(0.4)
    tasti("fnup")
    attendi_testo()
    time.sleep(3)

    a_riposo_dopo = pill_a_schermo()
    registro = log_da(inizio)

    if not a_riposo_prima:
        return False, "a riposo la pill non era a schermo: manca l'indicatore di stato"
    if not durante:
        return False, "la pill non era a schermo durante la dettatura"
    if not a_riposo_dopo:
        return False, "la pill e sparita dopo la dettatura invece di tornare a riposo"
    if "registrazione avviata" not in registro:
        return False, "il log non mostra la fase di registrazione"

    return True, "presente a riposo e in dettatura, fasi corrette"


def scenario_indicatore_di_prontezza():
    """L'app deve dire da sola se e pronta a dettare.

    E la domanda a cui prima non si poteva rispondere guardando lo schermo:
    l'unico modo di scoprire che mancava un permesso era premere fn e non
    ottenere niente, che dall'esterno e indistinguibile da un guasto."""
    registro = log_da(0)

    if "stato: pronta" in registro:
        return True, "l'app dichiara di essere pronta"
    if "stato: non pronta" in registro:
        return False, "l'app si dichiara non pronta: controlla permessi e chiave API"
    return False, "nessuno stato di prontezza pubblicato"


def scenario_appunti_intatti():
    """Il contenuto degli appunti dell'utente deve sopravvivere alla dettatura."""
    sentinella = "APPUNTI-DA-NON-TOCCARE-42"
    svuota_bersaglio()
    subprocess.run("pbcopy", input=sentinella, text=True, shell=True)
    time.sleep(0.3)
    detta(AUDIO[1])
    attendi_testo()
    time.sleep(1.5)
    finale = appunti()
    if finale != sentinella:
        return False, f"appunti alterati: {finale[:60]!r}"
    return True, "sentinella intatta"


# La testina della pill: larga 44 punti, alta 28 quando è aperta, a 6 punti
# dal bordo della tela. Sono le misure di overlay.rs e di pill.html.
TESTINA_MEZZA = 22
TESTINA_ALTA_MEZZA = 14
TELA = (484, 44)
TELA_MARGINE = 6


def scenario_pill_nello_schermo():
    """La pill sta tutta nello schermo, in ogni fase, e la sua finestra non
    cambia mai misura né posto.

    Prima la finestra si stringeva attorno alla pill, cinque misure diverse a
    ogni dettatura, e la pill cresceva dal centro: lasciata a ridosso del bordo
    destro finiva tagliata, a riposo di una ventina di punti e mentre si
    registrava del tempo intero."""
    svuota_bersaglio()
    misura = schermo()
    dove = testina()
    if not misura or not dove:
        return False, "non so quanto è grande lo schermo, o dove sta la testina"
    largo, alto = misura
    x, y, verso = dove

    prima = finestra_pill()
    tasti("fndown")
    time.sleep(0.6)
    durante = finestra_pill()
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(3.0)
    con_testo = finestra_pill()
    proc.wait()
    time.sleep(0.4)
    tasti("fnup")
    attendi_testo()
    time.sleep(0.3)
    appena_dopo = finestra_pill()
    time.sleep(2.5)
    dopo = finestra_pill()

    if prima is None:
        return False, "a riposo la pill non era a schermo"
    if (prima[2], prima[3]) != TELA:
        return False, f"la finestra misura {prima[2]:.0f}x{prima[3]:.0f}, non {TELA[0]}x{TELA[1]}"
    for nome, misurata in (("in ascolto", durante), ("con il testo", con_testo),
                           ("appena finito", appena_dopo), ("tornata a riposo", dopo)):
        if misurata != prima:
            return False, f"{nome} la finestra è {misurata}, a riposo era {prima}"
    if x - TESTINA_MEZZA < 0 or x + TESTINA_MEZZA > largo:
        return False, f"la testina (centro {x:.0f}) esce dallo schermo largo {largo:.0f}"
    if y - TESTINA_ALTA_MEZZA < 0 or y + TESTINA_ALTA_MEZZA > alto:
        return False, f"la testina (centro {y:.0f}) esce dallo schermo alto {alto:.0f}"
    if prima[0] < 0 or prima[0] + prima[2] > largo:
        return False, f"la tela va da {prima[0]:.0f} a {prima[0] + prima[2]:.0f}, lo schermo è largo {largo:.0f}"

    # La testina deve cadere dove dice il log, dal lato giusto della tela.
    atteso = (x + TESTINA_MEZZA + TELA_MARGINE - TELA[0]) if verso == "sinistra" \
        else (x - TESTINA_MEZZA - TELA_MARGINE)
    if abs(prima[0] - atteso) > 1 or abs(prima[1] - (y - TELA[1] / 2)) > 1:
        return False, f"la tela sta a {prima[0]:.0f}, {prima[1]:.0f}, ma con la testina a {x:.0f}, {y:.0f} doveva stare a {atteso:.0f}"

    return True, f"testina a {x:.0f}, {y:.0f}, nastro verso {verso}, finestra ferma in tutte le fasi"


def scenario_clic_passanti():
    """La tela trasparente della pill non ruba i clic: passano a quello che
    c'è sotto. La pill li prende solo sulla capsula, e solo dopo che il
    puntatore ci si è fermato sopra."""
    dove = testina()
    tela = finestra_pill()
    partenza = puntatore()
    if not dove or not tela:
        return False, "non so dove sta la pill"
    x, y, verso = dove

    sotto = subprocess.Popen(
        [str(QUI / "sotto"), *[str(int(v)) for v in tela], str(SOTTO_OUT)],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(1.0)

    def ricevuti():
        try:
            return len(SOTTO_OUT.read_text().splitlines())
        except FileNotFoundError:
            return 0

    try:
        inizio = log_lunghezza()
        # Un punto della tela dalla parte del nastro, lontano dalla testina.
        lontano = x - 200 if verso == "sinistra" else x + 200

        tasti("clic", lontano, y)
        time.sleep(0.3)
        sulla_tela = ricevuti()

        tasti("clic", x, y)
        time.sleep(0.5)
        sulla_testina = ricevuti() - sulla_tela

        tasti("vai", lontano, y - 140)
        time.sleep(0.7)
        registro = log_da(inizio)
    finally:
        sotto.terminate()
        if partenza:
            tasti("vai", *partenza)

    if sulla_tela != 1:
        return False, f"il clic sulla tela trasparente non è arrivato sotto ({sulla_tela} ricevuti)"
    if sulla_testina != 0:
        return False, "il clic sulla testina è passato sotto: la pill non lo ha preso"
    if "pill: puntatore sopra, afferrabile" not in registro:
        return False, "la pill non è diventata afferrabile con il puntatore sopra"
    if "pill: puntatore via, i clic passano" not in registro:
        return False, "la pill è rimasta afferrabile dopo che il puntatore se n'è andato"
    return True, "il clic sulla tela arriva sotto, quello sulla testina lo prende la pill"


def scenario_doppio_clic():
    """Un doppio clic sulla pill apre la finestra. Un clic solo, a riposo, non
    fa niente: la pill sta sopra tutto, e un clic finito lì per sbaglio non
    deve far comparire una finestra davanti al lavoro."""
    dove = testina()
    partenza = puntatore()
    if not dove:
        return False, "non so dove sta la testina"
    x, y, _ = dove

    try:
        inizio = log_lunghezza()
        tasti("clic", x, y)
        time.sleep(1.0)
        dopo_uno = log_da(inizio)

        inizio = log_lunghezza()
        tasti("doppio", x, y)
        time.sleep(1.0)
        dopo_due = log_da(inizio)
    finally:
        if partenza:
            tasti("vai", *partenza)
        porta_avanti_bersaglio()

    if "apro la finestra" in dopo_uno:
        return False, "un clic solo ha aperto la finestra"
    if "pill: doppio clic, apro la finestra" not in dopo_due:
        return False, "il doppio clic non ha aperto la finestra"
    return True, "un clic non fa niente, due aprono la finestra"


def scenario_trascinamento():
    """La pill si sposta trascinandola, resta dove la si lascia, e decide da
    che parte srotolare il nastro in base a dove si trova. Alla fine torna dove
    stava."""
    dove = testina()
    misura = schermo()
    partenza = puntatore()
    if not dove or not misura:
        return False, "non so dove sta la testina o quanto è grande lo schermo"
    x, y, verso = dove
    largo, _ = misura

    # Al centro dello schermo c'è spazio a destra: lì il nastro va a destra.
    nx, ny = round(largo / 2), round(y - 130)

    try:
        tasti("trascina", x, y, nx, ny)
        time.sleep(1.0)
        spostata = testina()
        tela = finestra_pill()

        tasti("trascina", nx, ny, x, y)
        time.sleep(1.0)
        tornata = testina()
    finally:
        if partenza:
            tasti("vai", *partenza)

    if not spostata or abs(spostata[0] - nx) > 2 or abs(spostata[1] - ny) > 2:
        return False, f"lasciata a {nx}, {ny}, la testina risulta a {spostata}"
    if spostata[2] != "destra":
        return False, f"al centro dello schermo il nastro va verso {spostata[2]}"
    if not tela or abs(tela[0] - (nx - TESTINA_MEZZA - TELA_MARGINE)) > 2:
        return False, f"la tela non ha seguito la testina: {tela}"
    if not tornata or abs(tornata[0] - x) > 2 or abs(tornata[1] - y) > 2 or tornata[2] != verso:
        return False, f"riportata a {x:.0f}, {y:.0f} verso {verso}, risulta {tornata}: VA RIMESSA A MANO"
    return True, f"spostata al centro (nastro a destra) e riportata a {x:.0f}, {y:.0f} (nastro a {verso})"


def scenario_stato_dichiarato():
    """La pill dice quello che sta facendo, e a riposo dice se c'è una
    dettatura che si può ancora recuperare.

    Si legge la riga con cui la pill vera si descrive, non il log: è quello
    che la pagina ha ricevuto e sta mostrando."""
    svuota_bersaglio()
    subprocess.run("pbcopy", input="", text=True, shell=True)

    a_riposo = stato_pill()

    tasti("fndown")
    time.sleep(0.25)
    proc = subprocess.Popen(["afplay", str(AUDIO[0])])
    time.sleep(2.0)
    in_ascolto = stato_pill()
    time.sleep(1.5)
    tasti("cmdv-con-fn")   # un tasto premuto con fn giù: annulla
    time.sleep(0.6)
    annullata = stato_pill()
    proc.wait()
    tasti("fnup")
    time.sleep(3.2)        # il messaggio ha il suo tempo, poi la pill torna a riposo
    in_sospeso = stato_pill()

    tasti("ripesca")
    testo = attendi_testo(timeout=20)
    time.sleep(2.0)
    alla_fine = stato_pill()

    if "Pronta" not in a_riposo:
        return False, f"a riposo dice: {a_riposo!r}"
    if "In ascolto" not in in_ascolto:
        return False, f"mentre si parla dice: {in_ascolto!r}"
    if "Annullata" not in annullata or "la recupera" not in annullata:
        return False, f"dopo l'annullamento dice: {annullata!r}"
    if "recupera" not in in_sospeso or "Pronta" not in in_sospeso:
        return False, f"con una dettatura in sospeso dice: {in_sospeso!r}"
    if "test" not in testo.lower():
        return False, f"il recupero non ha dato il testo dettato: {testo!r}"
    if "recupera" in alla_fine or "Pronta" not in alla_fine:
        return False, f"dopo il recupero dice ancora: {alla_fine!r}"
    return True, "pronta, in ascolto, annullata con il rimedio, in sospeso, di nuovo pronta"


SCENARI = {
    "singola": scenario_dettatura_singola,
    "consecutive": scenario_dettature_consecutive,
    "dopo-errore": scenario_dopo_un_errore,
    "tocco": scenario_tocco_accidentale,
    "rimbalzo": scenario_rimbalzo_del_tasto,
    "lunga": scenario_dettatura_lunga,
    "annulla": scenario_annullamento,
    "modificatore": scenario_modificatore_sfiorato,
    "combinazione": scenario_combinazione_di_tasti,
    "recupero": scenario_recupero_dopo_annullamento,
    "pill": scenario_pill_visibile,
    "schermo": scenario_pill_nello_schermo,
    "passanti": scenario_clic_passanti,
    "doppio-clic": scenario_doppio_clic,
    "trascina": scenario_trascinamento,
    "stato": scenario_stato_dichiarato,
    "prontezza": scenario_indicatore_di_prontezza,
    "appunti": scenario_appunti_intatti,
}


# ----------------------------------------------------------------- esecuzione

def prepara():
    if not BINARIO.exists():
        print(f"{ROSSO}L'app non e installata in {APP}{FINE}")
        sys.exit(2)

    sh("pkill -f 'Therminal Voice.app'")
    sh("pkill bersaglio")
    sh("pkill -f tools/sotto")
    time.sleep(1.5)

    global AVVIO_LOG
    AVVIO_LOG = log_lunghezza()

    subprocess.Popen([str(QUI / "bersaglio"), str(BERSAGLIO_OUT)],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.Popen(["open", "-a", str(APP)],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(f"{GRIGIO}avvio app e bersaglio, attendo che siano pronti...{FINE}")
    time.sleep(8)
    porta_avanti_bersaglio()


def main():
    richiesti = sys.argv[1:] or list(SCENARI)
    prepara()

    esiti = []
    for nome in richiesti:
        funzione = SCENARI.get(nome)
        if not funzione:
            print(f"{GIALLO}scenario sconosciuto: {nome}{FINE}")
            continue

        print(f"\n{GRIGIO}--- {nome} ---{FINE}")
        porta_avanti_bersaglio()
        inizio = log_lunghezza()
        try:
            ok, dettaglio = funzione()
        except Exception as errore:  # una prova che esplode e una prova fallita
            ok, dettaglio = False, f"eccezione: {errore}"

        segno = f"{VERDE}PASSA{FINE}" if ok else f"{ROSSO}FALLISCE{FINE}"
        print(f"{segno}  {nome}: {dettaglio}")
        if not ok:
            coda = log_da(inizio).strip().splitlines()[-14:]
            for riga in coda:
                print(f"{GRIGIO}    {riga}{FINE}")
        esiti.append((nome, ok, dettaglio))

    print(f"\n{'='*60}")
    passati = sum(1 for _, ok, _ in esiti if ok)
    colore = VERDE if passati == len(esiti) else ROSSO
    print(f"{colore}{passati}/{len(esiti)} scenari passati{FINE}")
    for nome, ok, dettaglio in esiti:
        print(f"  {'ok  ' if ok else 'NO  '}{nome}: {dettaglio}")

    sys.exit(0 if passati == len(esiti) else 1)


if __name__ == "__main__":
    main()
