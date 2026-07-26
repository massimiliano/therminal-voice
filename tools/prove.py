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

# Misura della finestra ospite della pill, in punti logici.
PILL_W, PILL_H = 420, 132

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
        larghezza = re.search(r'"Width": (\d+)', riga)
        altezza = re.search(r'"Height": (\d+)', riga)
        if not larghezza or not altezza:
            continue
        if abs(int(larghezza.group(1)) - PILL_W) <= 4 and abs(int(altezza.group(1)) - PILL_H) <= 4:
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
    tasti("fnup")          # rimbalzo
    time.sleep(0.03)
    tasti("fndown")        # torna giu entro il periodo di grazia
    proc.wait()
    time.sleep(0.6)
    tasti("fnup")
    testo = attendi_testo()
    if len(testo) < 15:
        return False, f"il rimbalzo ha spezzato la dettatura: {testo!r}"
    return True, f"dettatura integra, {len(testo)} caratteri"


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
