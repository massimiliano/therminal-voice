import { invoke } from "@tauri-apps/api/core";

// La dettatura con ElevenLabs vive in Rust, in src-tauri/src/scribe.rs. La prova
// della chiave passa da li invece che da una chiamata HTTP dalla finestra: quello
// che conta e che la chiave apra una sessione in tempo reale, e una chiave con
// permessi limitati puo farlo senza poter leggere l'account.
export async function testScribeConnection(apiKey) {
  try {
    await invoke("test_scribe_connection", { apiKey });
  } catch (error) {
    throw new Error(typeof error === "string" ? error : error?.message || "");
  }
}

// I nomi propri piu frequenti nella cronologia, esclusi quelli gia in lista. Li
// cerca il lato nativo, che e dove sta la cronologia: i testi non escono dal
// computer.
export async function suggestKeyterms(existing) {
  return invoke("suggest_keyterms", { existing });
}
