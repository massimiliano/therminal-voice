// Confronto fra motori: attesa dopo il rilascio del tasto e parole sbagliate,
// sullo stesso audio. Vedi docs/TEMPO-REALE.md per i numeri del 28/11/2026.
//
//   ELEVENLABS_API_KEY=... GROQ_API_KEY=... node confronto-motori.mjs <cartella> [giri]
//
// La cartella contiene `frasi.txt`, una frase per riga, e per ogni riga il suo
// audio `f1.wav`, `f2.wav`, ... in WAV mono a 16 kHz, 16 bit. Per esempio:
//
//   say -v Alice -o f1.aiff "$(sed -n 1p frasi.txt)"
//   afconvert -f WAVE -d LEI16@16000 -c 1 f1.aiff f1.wav
//
// Entrano nel confronto solo i motori di cui c'e la chiave (anche
// OPENAI_API_KEY). Facoltative: ONLY=espressione per scegliere i motori,
// KEYTERMS=a,b,c per i termini dei modelli in tempo reale.
import fs from "node:fs";
import path from "node:path";

const DIR = process.argv[2];
const ROUNDS = Number(process.argv[3] || 2);
const ELK = (process.env.ELEVENLABS_API_KEY || "").trim();
const GROQ = (process.env.GROQ_API_KEY || "").trim();
const OAI = (process.env.OPENAI_API_KEY || "").trim();
if (!DIR) { console.error("uso: node confronto-motori.mjs <cartella> [giri]"); process.exit(2); }

const refs = fs.readFileSync(path.join(DIR, "frasi.txt"), "utf8").trim().split("\n");
const wavs = refs.map((_, i) => fs.readFileSync(path.join(DIR, `f${i + 1}.wav`)));

const words = (s) =>
  s.toLowerCase().normalize("NFC").replace(/[^\p{L}\p{N}\s]/gu, " ").split(/\s+/).filter(Boolean);
function wer(ref, hyp) {
  const r = words(ref), h = words(hyp);
  const d = Array.from({ length: r.length + 1 }, (_, i) => [i, ...Array(h.length).fill(0)]);
  for (let j = 1; j <= h.length; j++) d[0][j] = j;
  for (let i = 1; i <= r.length; i++)
    for (let j = 1; j <= h.length; j++)
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (r[i - 1] === h[j - 1] ? 0 : 1));
  return d[r.length][h.length] / r.length;
}

function pcmOf(wav) {
  let off = 12;
  while (off < wav.length) {
    const id = wav.toString("ascii", off, off + 4);
    const size = wav.readUInt32LE(off + 4);
    if (id === "data") return wav.subarray(off + 8, off + 8 + size);
    off += 8 + size + (size % 2);
  }
  throw new Error("chunk data non trovato");
}

async function retry(fn, tries = 3) {
  let last;
  for (let i = 0; i < tries; i++) {
    try { return await fn(); } catch (e) { last = e; await new Promise((r) => setTimeout(r, 800)); }
  }
  throw last;
}

async function postForm(url, headers, fields, wav) {
  const fd = new FormData();
  fd.append("file", new Blob([wav], { type: "audio/wav" }), "dettatura.wav");
  for (const [k, v] of Object.entries(fields)) fd.append(k, v);
  const t0 = performance.now();
  const res = await fetch(url, { method: "POST", headers, body: fd });
  const body = await res.json();
  const ms = performance.now() - t0;
  if (!res.ok) throw new Error(`${res.status} ${JSON.stringify(body).slice(0, 200)}`);
  return { ms, text: body.text ?? "" };
}

const groq = (wav) =>
  postForm("https://api.groq.com/openai/v1/audio/transcriptions", { Authorization: `Bearer ${GROQ}` },
    { model: "whisper-large-v3-turbo", language: "it", response_format: "json" }, wav);
const gpt = (wav) =>
  postForm("https://api.openai.com/v1/audio/transcriptions", { Authorization: `Bearer ${OAI}` },
    { model: "gpt-transcribe", language: "it" }, wav);
const scribeBatch = (model) => (wav) =>
  postForm("https://api.elevenlabs.io/v1/speech-to-text", { "xi-api-key": ELK },
    { model_id: model, language_code: "it" }, wav);

// Streaming: si manda l'audio al ritmo reale mentre "si parla", poi commit al rilascio.
// Il tempo che conta e quello fra l'ultimo pezzo (il rilascio) e il testo definitivo.
const scribeLive = (model) => (wav) =>
  new Promise((resolve, reject) => {
    const pcm = pcmOf(wav);
    const url = `wss://api.elevenlabs.io/v1/speech-to-text/realtime?model_id=${model}` +
      `&audio_format=pcm_16000&language_code=it&commit_strategy=manual` + (process.env.KEYTERMS ? process.env.KEYTERMS.split(",").map((k) => `&keyterms=${encodeURIComponent(k)}`).join("") : "");
    const tOpen = performance.now();
    const ws = new WebSocket(url, { headers: { "xi-api-key": ELK } });
    let connectMs = 0, tRelease = 0, firstPartialMs = null, committed = [];
    const timer = setTimeout(() => { ws.close(); reject(new Error("timeout")); }, 90000);
    ws.onerror = (e) => { clearTimeout(timer); reject(new Error("ws error " + (e.message || ""))); };
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data);
      if (m.message_type === "session_started") {
        connectMs = performance.now() - tOpen;
        const CH = 3200; // 100 ms a 16 kHz, 16 bit
        const tStart = performance.now();
        let i = 0;
        const send = () => {
          const chunk = pcm.subarray(i * CH, (i + 1) * CH);
          const last = (i + 1) * CH >= pcm.length;
          ws.send(JSON.stringify({ message_type: "input_audio_chunk", audio_base_64: Buffer.from(chunk).toString("base64"),
            commit: last, sample_rate: 16000 }));
          if (last) { tRelease = performance.now(); return; }
          i++;
          setTimeout(send, Math.max(0, tStart + i * 100 - performance.now()));
        };
        send();
      } else if (m.message_type === "partial_transcript") {
        if (firstPartialMs === null && m.text) firstPartialMs = performance.now() - tOpen - connectMs;
      } else if (m.message_type === "committed_transcript" || m.message_type === "committed_transcript_with_timestamps") {
        // Un commit lungo puo arrivare in piu pezzi: si raccolgono tutti e il
        // tempo e quello dell'ultimo pezzo, dopo 1,5 s di silenzio dal server.
        committed.push(m.text);
        if (!tRelease) return;
        const ms = performance.now() - tRelease;
        clearTimeout(timer);
        clearTimeout(ws._quiet);
        ws._quiet = setTimeout(() => {
          ws.close();
          resolve({ ms, text: committed.join(" "), connectMs, firstPartialMs });
        }, 1500);
      } else if (/error/i.test(m.message_type)) {
        clearTimeout(timer); ws.close(); reject(new Error(JSON.stringify(m).slice(0, 200)));
      }
    };
  });

const ENGINES = [
  GROQ && ["Groq whisper-large-v3-turbo", groq],
  OAI && ["OpenAI gpt-transcribe", gpt],
  ELK && ["ElevenLabs scribe_v3 (intero)", scribeBatch("scribe_v3")],
  ELK && ["ElevenLabs scribe_v2_realtime", scribeLive("scribe_v2_realtime")],
  ELK && ["ElevenLabs scribe_v3_live", scribeLive("scribe_v3_live")],
].filter(Boolean);

const ONLY = process.env.ONLY ? new RegExp(process.env.ONLY) : null;
const out = {};
for (let r = 0; r < ROUNDS; r++) {
  for (let s = 0; s < wavs.length; s++) {
    for (const [name, fn] of ENGINES) {
      if (ONLY && !ONLY.test(name)) continue;
      try {
        const res = await retry(() => fn(wavs[s]));
        (out[name] ??= []).push({ s, ms: res.ms, wer: wer(refs[s], res.text), text: res.text, connectMs: res.connectMs });
      } catch (e) {
        (out[name] ??= []).push({ s, error: String(e.message || e) });
      }
    }
  }
}
fs.writeFileSync(path.join(DIR, "risultati.json"), JSON.stringify(out, null, 2));
const med = (a) => { const b = [...a].sort((x, y) => x - y); return b.length ? b[Math.floor((b.length - 1) / 2)] : NaN; };
for (const [name, rows] of Object.entries(out)) {
  const ok = rows.filter((x) => !x.error);
  const ms = ok.map((x) => x.ms);
  const w = ok.reduce((a, x) => a + x.wer, 0) / (ok.length || 1);
  const conn = ok.filter((x) => x.connectMs).map((x) => x.connectMs);
  console.log(`${name.padEnd(36)} attesa mediana ${med(ms).toFixed(0).padStart(5)} ms  (min ${Math.min(...ms).toFixed(0)}, max ${Math.max(...ms).toFixed(0)})  WER ${(w * 100).toFixed(1)}%` +
    (conn.length ? `  connessione ${med(conn).toFixed(0)} ms` : "") + `  errori ${rows.length - ok.length}`);
}
console.log("\nTesti del primo giro:");
for (const [name, rows] of Object.entries(out)) for (const x of rows.slice(0, 3)) console.log(`[${name}] f${x.s + 1}: ${x.error ? "ERRORE " + x.error : x.text}`);
