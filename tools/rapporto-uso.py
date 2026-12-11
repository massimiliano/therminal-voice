#!/usr/bin/env python3
"""Cosa e successo davvero alle dettature, letto dal log dell'app.

Le soglie del tempo reale, la regola sui modificatori e il ripescaggio sono
state decise guardando l'uso vero, non le prove. Questo script rifa quelle
letture, cosi dopo qualche settimana si vede se le scelte reggono:

    python3 rapporto-uso.py            # ultimi 7 giorni
    python3 rapporto-uso.py 30         # ultimi 30 giorni
    python3 rapporto-uso.py tutto      # tutto il log

Legge solo il log locale. Non stampa mai il testo delle dettature.
"""

import re
import statistics
import sys
import time
from collections import Counter
from pathlib import Path

LOG = Path.home() / "Library/Logs/com.therminal.voice/therminal-voice-debug.log"

RIGA = re.compile(r"(\d+\.\d+) \[backend\] (.*)")


def leggi(da):
    righe = []
    try:
        testo = LOG.read_text(errors="replace")
    except FileNotFoundError:
        print(f"log non trovato: {LOG}")
        sys.exit(2)

    for riga in testo.split("\n"):
        trovato = RIGA.match(riga)
        if trovato and float(trovato.group(1)) >= da:
            righe.append((float(trovato.group(1)), trovato.group(2)))
    return righe


def quota(parte, totale):
    return f"{100 * parte / totale:.0f}%" if totale else "-"


def mediana(valori):
    return f"{statistics.median(valori):.0f}" if valori else "-"


def percentile(valori, p):
    if not valori:
        return "-"
    ordinati = sorted(valori)
    return f"{ordinati[min(len(ordinati) - 1, len(ordinati) * p // 100)]:.0f}"


def main():
    argomento = sys.argv[1] if len(sys.argv) > 1 else "7"
    if argomento == "tutto":
        da, periodo = 0, "tutto il log"
    else:
        giorni = int(argomento)
        da, periodo = time.time() - giorni * 86400, f"ultimi {giorni} giorni"

    righe = leggi(da)
    if not righe:
        print(f"nessuna riga nel periodo ({periodo})")
        return

    print(f"Therminal Voice, {periodo}")
    print(
        f"dal {time.strftime('%d/%m/%Y %H:%M', time.localtime(righe[0][0]))} "
        f"al {time.strftime('%d/%m/%Y %H:%M', time.localtime(righe[-1][0]))}\n"
    )

    # --- Da dove e arrivato il testo, e quanto si e aspettato
    strade = {}
    for _, testo in righe:
        trovato = re.search(r"pipeline: trascritto in (\d+) ms(?: con ([^,]+))?", testo)
        if trovato:
            strade.setdefault(trovato.group(2) or "groq (versioni fino alla 0.1.13)", []).append(
                int(trovato.group(1))
            )

    totale = sum(len(attese) for attese in strade.values())
    print(f"DETTATURE TRASCRITTE: {totale}")
    for nome, attese in sorted(strade.items(), key=lambda voce: -len(voce[1])):
        print(
            f"  {nome:34s} {len(attese):5d}  {quota(len(attese), totale):>4s}   "
            f"attesa mediana {mediana(attese)} ms, 90% sotto {percentile(attese, 90)} ms"
        )

    # --- Perche il tempo reale ha rinunciato
    rinunce = Counter()
    for _, testo in righe:
        trovato = re.search(r"tempo reale non disponibile \((.*?)\), passo alla riserva", testo)
        if trovato:
            rinunce[re.sub(r"\d+", "N", trovato.group(1))[:70]] += 1

    if rinunce:
        print("\nIL TEMPO REALE HA RINUNCIATO:")
        for motivo, volte in rinunce.most_common(6):
            print(f"  {volte:4d}  {motivo}")

    # --- Durate, e quante lunghe sono rimaste in tempo reale
    lunghe = lunghe_in_tempo_reale = 0
    ultima_durata = None
    for _, testo in righe:
        trovato = re.search(r"cattura chiusa: \d+ campioni, (\d+) ms", testo)
        if trovato:
            ultima_durata = int(trovato.group(1))
            continue
        trovato = re.search(r"pipeline: trascritto in \d+ ms(?: con ([^,]+))?", testo)
        if trovato and ultima_durata is not None:
            if ultima_durata > 26000:
                lunghe += 1
                if trovato.group(1) == "scribe in tempo reale":
                    lunghe_in_tempo_reale += 1
            ultima_durata = None

    if lunghe:
        print(
            f"\nDETTATURE OLTRE I 26 SECONDI: {lunghe}, di cui in tempo reale "
            f"{lunghe_in_tempo_reale} ({quota(lunghe_in_tempo_reale, lunghe)})"
        )

    # --- Quello che non e diventato testo
    conta = lambda motivo: sum(1 for _, testo in righe if motivo in testo)
    print("\nNON ARRIVATE:")
    print(f"  fallite, audio tenuto da parte      {conta('audio tenuto da parte') - conta('annullata dopo'):5d}")
    print(f"  fallite e perse (fino alla 0.2.0)   {conta('coordinatore: fallita: trascrizione non riuscita'):5d}")
    print(f"  annullate, audio tenuto da parte    {conta('annullata dopo'):5d}")
    print(f"  recuperate con la scorciatoia       {conta('riprovo la dettatura rimasta in sospeso'):5d}")
    print(f"  riprovate da sole dopo un errore    {conta('riprovo fra poco'):5d}")

    # --- Annullamenti: quanto si era gia parlato
    inizio, dopo = None, []
    for istante, testo in righe:
        if "registrazione avviata" in testo:
            inizio = istante
        elif "dettatura annullata (" in testo and inizio:
            dopo.append(istante - inizio)
            inizio = None

    print("\nGESTI:")
    print(f"  annullati                           {len(dopo):5d}  di cui dopo piu di 2 s di parlato: {sum(1 for d in dopo if d >= 2)}")
    print(f"  modificatori ignorati a meta frase  {conta('modificatore premuto a dettatura avviata'):5d}")
    print(f"  troppo brevi                        {conta('gesto troppo breve'):5d}")
    print(f"  senza parlato                       {conta('nessun parlato rilevato'):5d}")
    print(f"  microfono muto                      {conta('il microfono non ha consegnato audio'):5d}")

    # --- Ripescaggi: quando, e verso quale applicazione
    ultimo_inserimento, ultima_app, vicini, lontani = None, None, [], 0
    app_vista = None
    app_dei_vicini = Counter()
    for istante, testo in righe:
        if testo.startswith("incolla: verso "):
            # L'incolla che precede "inserito" e quello della dettatura; quello
            # che precede "ripescaggio: reinserita" e il secondo tentativo.
            app_vista = testo[len("incolla: verso "):].strip()
        elif "coordinatore: inserito" in testo:
            ultimo_inserimento, ultima_app = istante, app_vista
        elif "ripescaggio: reinserita" in testo and ultimo_inserimento:
            if istante - ultimo_inserimento <= 15:
                vicini.append(istante - ultimo_inserimento)
                app_dei_vicini[ultima_app or "non registrata"] += 1
            else:
                lontani += 1

    print("\nRIPESCAGGI DELL'ULTIMO TESTO:")
    print(f"  entro 15 s dall'inserimento         {len(vicini):5d}  (il testo non era arrivato dove serviva)")
    print(f"  piu tardi                           {lontani:5d}  (testo riusato)")
    if vicini:
        print("  dove era stato incollato la prima volta:")
        for app, volte in app_dei_vicini.most_common(8):
            print(f"    {volte:4d}  {app}")

    # --- Dove finiscono le dettature
    destinazioni = Counter(
        testo[len("incolla: verso "):].strip()
        for _, testo in righe
        if testo.startswith("incolla: verso ")
    )
    if destinazioni:
        print("\nDOVE SI DETTA:")
        for app, volte in destinazioni.most_common(8):
            print(f"  {volte:5d}  {app}")


if __name__ == "__main__":
    main()
