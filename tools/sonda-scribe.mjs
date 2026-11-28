// Sonda del protocollo in tempo reale di ElevenLabs Scribe.
//
// Spedisce un file al ritmo reale, come farebbe il microfono, e stampa tutto
// quello che il servizio risponde con il suo istante. E lo strumento con cui
// sono stati trovati i tre fatti su cui si regge src-tauri/src/scribe.rs, e
// serve a ricontrollarli quando il modello cambia. Vedi docs/TEMPO-REALE.md.
//
//   ELEVENLABS_API_KEY=... node sonda-scribe.mjs frase.wav [modello]
//
// Il file deve essere WAV mono a 16 kHz, 16 bit. Variabili facoltative:
//   DUR=25          usa solo i primi 25 secondi
//   COMMITS=21,47   conferma dopo i pezzi indicati (un pezzo sono 100 ms)
//   PARTIALS=1      stampa anche i testi parziali
//   EXTRA="&no_verbatim=true"   parametri in piu nella richiesta
//   WAIT=4000       quanto restare in ascolto dopo il rilascio, in millisecondi
import fs from "node:fs";
const ELK = (process.env.ELEVENLABS_API_KEY || "").trim();
if (!ELK || !process.argv[2]) { console.error("uso: ELEVENLABS_API_KEY=... node sonda-scribe.mjs frase.wav [modello]"); process.exit(2); }
const [,, wavPath, model = "scribe_v3_live"] = process.argv;
const wav = fs.readFileSync(wavPath);
let off = 12, pcm; while (off < wav.length) { const id = wav.toString("ascii", off, off + 4), sz = wav.readUInt32LE(off + 4); if (id === "data") { pcm = wav.subarray(off + 8, off + 8 + sz); break; } off += 8 + sz + (sz % 2); }
if (process.env.DUR) pcm = pcm.subarray(0, Math.floor(Number(process.env.DUR) * 16000) * 2);
const commitsAt = new Set((process.env.COMMITS || "").split(",").filter(Boolean).map(Number));
const url = `wss://api.elevenlabs.io/v1/speech-to-text/realtime?model_id=${model}&audio_format=pcm_16000&language_code=it&commit_strategy=manual${process.env.EXTRA || ""}`;
const ws = new WebSocket(url, { headers: { "xi-api-key": ELK } });
const t0 = performance.now(); let tRel = 0; const commits = []; let lastPartial = "";
const T = () => ((performance.now() - t0) / 1000).toFixed(2);
ws.onerror = (e) => console.log("ERRORE WS", e.message || "");
ws.onclose = (e) => console.log(T(), "chiuso", e.code, e.reason || "");
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.message_type === "session_started") {
    const CH = 3200, tS = performance.now(); let i = 0;
    const send = () => { const c = pcm.subarray(i * CH, (i + 1) * CH), last = (i + 1) * CH >= pcm.length;
      const commit = last || commitsAt.has(i);
      ws.send(JSON.stringify({ message_type: "input_audio_chunk", audio_base_64: Buffer.from(c).toString("base64"), commit, sample_rate: 16000 }));
      if (commit && !last) console.log(T(), `commit al pezzo ${i} (${(i / 10).toFixed(1)} s)`);
      if (last) { tRel = performance.now(); console.log(T(), `RILASCIO a ${(pcm.length / 32000).toFixed(1)} s di audio`); setTimeout(() => { console.log("ULTIMO PARZIALE:", JSON.stringify(lastPartial).slice(-160)); console.log("TESTO:", commits.join(" | ")); ws.close(); }, Number(process.env.WAIT || 4000)); return; }
      i++; setTimeout(send, Math.max(0, tS + i * 100 - performance.now())); };
    send();
  } else if (m.message_type.startsWith("committed")) {
    commits.push(m.text);
    console.log(T(), "COMMITTED", tRel ? `+${Math.round(performance.now() - tRel)} ms` : "(in corsa)", JSON.stringify(m.text).slice(0, 110), `[${m.text.length} car]`);
  } else if (m.message_type === "partial_transcript") {
    lastPartial = m.text; if (process.env.PARTIALS) console.log(T(), "parziale", `[${m.text.length} car]`, JSON.stringify(m.text).slice(-70));
  } else console.log(T(), m.message_type, JSON.stringify(m).slice(0, 220));
};
