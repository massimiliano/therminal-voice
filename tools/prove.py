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


def tasti(sottocomando):
    subprocess.run([str(QUI / "tasti"), sottocomando], check=False)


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
    visibili. E l'unico controllo che vale: il log puo dire che l'abbiamo
    mostrata mentre lo schermo resta vuoto, ed e successo davvero.

    Riconosce la pill dalla misura della sua finestra ospite, non dal nome
    dell'app: la finestra delle impostazioni appartiene alla stessa app, e
    contarla faceva passare per "pill presente" una schermata che non c'entra
    niente. Il nome sarebbe stato piu diretto, ma leggerlo richiede il permesso
    di registrazione dello schermo, e una prova che dipende da un permesso in
    piu fallisce per il motivo sbagliato."""
    out = sh(f'"{QUI}/winck"').stdout
    for riga in out.splitlines():
        if "owner=Therminal" not in riga:
            continue
        # Il nome distingue la pill dalla finestra impostazioni, che appartiene
        # alla stessa app. Prima il riconoscimento era sulla misura, e si e
        # rotto appena la finestra ha cominciato a stringersi attorno al
        # contenuto: la prova falliva mentre l'app funzionava.
        if 'name="Therminal Voice"' in riga:
            return True
    return False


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


SCENARI = {
    "singola": scenario_dettatura_singola,
    "consecutive": scenario_dettature_consecutive,
    "dopo-errore": scenario_dopo_un_errore,
    "tocco": scenario_tocco_accidentale,
    "rimbalzo": scenario_rimbalzo_del_tasto,
    "lunga": scenario_dettatura_lunga,
    "annulla": scenario_annullamento,
    "pill": scenario_pill_visibile,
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
    time.sleep(1.5)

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
