# Dettatura in tempo reale

Dalla 0.2.0 il motore predefinito è ElevenLabs Scribe v3 Live: l'audio parte
mentre si parla, e al rilascio del tasto il testo arriva in circa due decimi di
secondo. Questo documento dice perché, con quali misure, e cosa resta da
dimostrare. Le misure sono del 28 novembre 2026.

Quello che è venuto dopo, cioè le dettature che non si perdono più, il filtro
sull'audio e il testo nella pill, sta in `AFFIDABILITA.md`.

## Da dove si partiva

Fino alla 0.1.13 il motore era uno solo, Groq Whisper (`whisper-large-v3-turbo`).
Tutta la registrazione partiva al rilascio, quindi l'attesa cresceva con la
frase. Dal log dell'app, sull'ultima dettatura vera fatta con quella versione:
33 secondi di parlato, 1.137 ms di attesa.

L'uso reale, dalla cronologia dell'app (3.562 dettature in quattro mesi, 15 ore
di parlato):

| durata | quota |
| --- | --- |
| fino a 12 secondi | 54% |
| fino a 20 secondi | 75% |
| fino a 26 secondi | 84% |
| da 26 a 60 secondi | 14% |
| oltre 60 secondi | 2% |

La mediana è 10,9 secondi, il novantesimo percentile 32. Le dettature lunghe
sono poche ma portano più testo, quindi non si possono trattare da caso raro.

## Quale modello

Classifica di Artificial Analysis per lo streaming, letta il 28/11/2026. Misura
parole sbagliate e tempo alla trascrizione finale, quasi tutto su audio inglese.

| modello | parole sbagliate | tempo al testo finale | prezzo per 1000 minuti |
| --- | --- | --- | --- |
| Zoom Scribe V2.1 Pro Live | 2,44% | 0,66 s | 6,67 $ |
| MAI-Transcribe-2-Streaming (Microsoft) | 2,51% | 0,13 s | 9,00 $ |
| Grok Voice Transcribe 2.0 | 2,73% | 0,49 s | 3,33 $ |
| **ElevenLabs Scribe v3 Live** | **2,86%** | **0,08 s** | **3,67 $** |
| ElevenLabs Scribe v2 Realtime | 3,59% | 0,14 s | 6,50 $ |

Sulla classifica senza streaming Whisper Large v3 Turbo, quello di Groq, sta al
4,62%; Scribe v3 all'1,95%, secondo dietro un modello Alibaba ancora in
anteprima.

Scribe v3 Live è il più veloce del gruppo di testa e sta a quattro decimi di
punto dal più preciso. È anche l'unico di cui c'era già una chiave.

## Confronto in italiano

Tre frasi da dettatura di sei secondi, lette dalla voce sintetica "Alice" di
macOS, tre giri. L'attesa è il tempo fra il rilascio e il testo, misurato dalla
stessa connessione da cui si usa l'app. Si rifà con `tools/confronto-motori.mjs`.

| motore | attesa mediana | parole sbagliate |
| --- | --- | --- |
| Groq whisper-large-v3-turbo | 565 ms | 11,8% |
| OpenAI gpt-transcribe | 1.138 ms | 8,3% |
| ElevenLabs Scribe v3, intero | 840 ms | 8,3% |
| ElevenLabs Scribe v2 Realtime | 208 ms | 8,3% |
| **ElevenLabs Scribe v3 Live** | **219 ms** | **5,0%** |
| Scribe v3 Live con i termini | 208 ms | 3,3% |

Gli errori stavano quasi tutti sui nomi: "Vercell", "growth" al posto di Groq,
"Cloud Code". Con i termini dichiarati (Groq, Claude Code, Therminal Voice,
Vercel) Scribe v3 Live li scrive giusti.

Su registrazioni lunghe la trascrizione intera rallenta, e quella di Scribe più
di quella di Groq:

| durata | Scribe v3 intero | Groq |
| --- | --- | --- |
| 38 secondi | 2,2 - 2,7 s | 1,1 s |
| 76 secondi | 3,3 - 3,4 s | 2,4 s |
| 153 secondi | 4,8 - 5,6 s | 4,3 s |

È il motivo per cui la trascrizione intera è la riserva e non la strada
principale, anche se come modello è il più preciso dei tre.

## Tre cose che il servizio fa e che non stanno scritte

Trovate con `tools/sonda-scribe.mjs`, che spedisce un file al ritmo reale e
stampa ogni risposta. Decidono la forma di `src-tauri/src/scribe.rs`.

**Oltre i trenta secondi senza conferma il modello riparte da capo.** La
documentazione dice che un segmento viene confermato da solo dopo circa 36
secondi. Quello che succede è diverso: verso i 31 secondi i testi parziali si
azzerano e ricominciano dall'inizio dell'audio, e la conferma finale restituisce
solo la parte che il modello ha fatto in tempo a rileggere. Con un segmento da
35 secondi sono tornati i primi cinque. A 25 e a 30 secondi il testo torna
intero.

**Confermare a metà frase costa qualità.** Ogni segmento confermato viene chiuso
come una frase. Con due conferme dentro le pause di una frase sola:

```
detto:    Scrivi a Massimiliano che il deploy su Vercel è andato bene e che
          domani sistemiamo il dominio su Cloudflare.
ottenuto: Scrivi a Massimiliano che il deploy. | Su Vercelli è andato bene e che
          domani? | Sistemiamo il dominio su Cloudflare.
```

Punti e maiuscole inventati, e una parola persa per mancanza di contesto. La
stessa frase senza conferme intermedie torna perfetta.

**Una conferma con meno di 0,3 secondi di audio nuovo chiude la sessione.** Non
un errore da ignorare: `commit_throttled`, e la connessione cade.

Una quarta cosa, utile: durante una pausa a metà frase il modello scrive nel
testo parziale prima un trattino ("che il deploy-") e, se la pausa dura, dei
puntini ("e che domani..."). A fine frase scrive il punto entro due o tre
decimi. Non è un segnale sicuro, in una pausa di sette decimi a metà frase il
trattino è diventato un punto, ma distingue la maggior parte dei casi.

## La regola

1. La sessione si apre alla pressione di fn, non al rilascio. La connessione
   costa da tre a cinque decimi di secondo, e spesi mentre si sta già parlando
   non li paga nessuno. L'audio registrato nel frattempo parte tutto insieme
   appena la connessione è pronta.
2. Un segmento solo finché si può. Sotto i 12 secondi non si conferma mai: è più
   di metà delle dettature, e non devono pagare un rischio che a loro non serve.
3. Fra i 12 e i 26 secondi si conferma una volta sola, e solo quando tre cose
   sono vere insieme: chi parla tace da almeno tre decimi, il testo parziale più
   recente finisce con un punto, e quel testo è arrivato a silenzio già
   cominciato.
4. Se a 26 secondi un punto così non è arrivato, si rinuncia allo streaming. Al
   rilascio la stessa registrazione viene trascritta tutta insieme da Scribe v3.
   Lenta ma intera batte veloce ma monca.
5. Se ElevenLabs non risponde affatto e c'è una chiave Groq, trascrive Groq.

Le soglie del punto 3 erano più strette, 16 secondi e quattro decimi. Su cinque
spezzoni di parlato vero da 45 secondi, due non trovavano un confine e finivano
sulla strada lenta. Con 12 secondi e tre decimi lo trovano tutti e cinque.

Le esitazioni ("ehm", "mmm") le toglie il modello con `no_verbatim`, che è una
sua modalità e non una riscrittura: sulla frase di prova "cioè no, apri main" è
rimasto com'era. Senza, Scribe le trascrive tutte, cosa che Whisper non faceva.

## Verifiche

**Test unitari**, `cargo test --lib`: 24, fra cui la garanzia che l'audio letto a
pezzi durante la dettatura coincide campione per campione con la registrazione
intera ricampionata alla fine, a 44,1, 48 e 96 kHz, mono e stereo. Senza, nel
punto in cui la coda si attacca allo streaming ci sarebbe un salto.

**Il client con un file al posto del microfono**, `scribe::tests::dal_vivo`:

| audio | attesa | segmenti | esito |
| --- | --- | --- | --- |
| 1 secondo, "Sì, va bene." | 216 ms | 1 | esatto |
| 6 secondi | 227 ms | 1 | esatto, con "Claude Code" e "Therminal Voice" |
| 7 secondi con due pause a metà frase | 218 ms | 1 | frase intatta |
| 38 secondi, pause fra le frasi | 206 ms | 3 | 661 caratteri su 661 |
| 35 secondi senza pause | 2.563 ms | riserva | 661 caratteri su 661 |

**Parlato vero**, spezzoni di call a più voci, quindi più difficili di una
dettatura. Manca una trascrizione umana di riferimento: la colonna "diverse" è
la quota di parole diverse da Scribe v3 intero sullo stesso audio, e dice quanto
le due strade si somigliano, non quanto sbagliano.

| durata | attesa | segmenti | diverse dal riferimento | Groq, diverse dal riferimento |
| --- | --- | --- | --- | --- |
| 10 secondi | 216 ms | 1 | 17% | 17% |
| 20 secondi | 230 ms | 2 | 6% | 6% |
| 45 secondi | 235 ms | 3 | 19% | 23% |
| 45 secondi | 203 ms | 3 | 9% | 23% |
| 45 secondi | 219 ms | 4 | 14% | 29% |
| 45 secondi | 239 ms | 3 | 10% | 24% |
| 60 secondi | 226 ms | 3 | 19% | 46% |

Le differenze sono sparse lungo il testo, non raccolte attorno ai punti di
conferma, e il numero di frasi resta quello del riferimento con al più una in
più: le conferme intermedie non stanno spezzando le frasi.

**L'app installata**, con `tools/prove.py`: audio dagli altoparlanti, microfono
vero, testo controllato nel campo di un'altra applicazione. Dieci scenari su
dieci.

| scenario | cosa è successo |
| --- | --- |
| dettatura da 6 secondi | testo esatto, da 191 a 224 ms dopo il rilascio in nove dettature |
| quattro di fila | 4 su 4 |
| dettatura da 30 secondi | 77 parole su 76, 228 ms, tre segmenti |
| rimbalzo del tasto | frase intera, rilascio annullato |
| annullamento con fn più un tasto | sessione chiusa, nessun testo |
| 35 secondi senza pause | strada di riserva, 2.220 ms, testo completo |
| chiave ElevenLabs sbagliata | Groq di riserva, 1.152 ms, testo completo |

## Cosa non è dimostrato

- **La voce di chi usa l'app.** Le prove sull'app usano una voce sintetica
  riprodotta dagli altoparlanti; il parlato vero è passato solo dal client, da
  file. Nessuno ha ancora dettato a voce con la 0.2.0 nel momento in cui questo
  documento è stato scritto.
- **Quante parole sbaglia davvero in italiano.** Le classifiche sono in inglese,
  le frasi di prova sono nove e sintetiche, e sul parlato vero manca il
  riferimento umano.
- **Quante dettature lunghe finiscono sulla strada lenta.** Dipende da come si
  parla. Nel log ogni rinuncia lascia una riga, e contarle dopo qualche
  settimana d'uso dice se le soglie vanno toccate:

  ```bash
  grep -c "tempo reale non disponibile" ~/Library/Logs/com.therminal.voice/therminal-voice-debug.log
  grep -c "con scribe in tempo reale" ~/Library/Logs/com.therminal.voice/therminal-voice-debug.log
  ```

- **Il punto come segnale di fine frase.** Con una pausa lunga a metà frase il
  modello può scrivere un punto dove non c'è. In quel caso la frase esce
  spezzata in due, con una maiuscola di troppo. Riguarda solo le dettature
  oltre i 12 secondi.
- **Le pause sotto rumore di fondo forte.** La soglia del silenzio segue il
  fondo e il picco di ogni registrazione, ed è provata sui livelli di una stanza
  normale e di un microfono regolato molto basso, non in un ambiente rumoroso.
  Se non trova pause, la conseguenza è la strada lenta, non un testo sbagliato.

## Costi

Il tempo reale costa 0,22 $ per ora di audio, più 0,05 $ con i termini. Con
l'uso misurato, meno di quattro ore al mese, è circa un dollaro al mese. La
trascrizione intera di riserva costa 0,20 $ l'ora.
