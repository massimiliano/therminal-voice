import { fetch } from "@tauri-apps/plugin-http";

// Trascrizione e riscrittura vivono in Rust, in src-tauri/src/groq.rs. Qui resta
// solo la prova della chiave, che serve alla schermata impostazioni e che ha
// senso fare da dove l'utente la incolla.
const GROQ_BASE_URL = "https://api.groq.com/openai/v1";

export async function testGroqConnection(apiKey) {
  const response = await fetch(`${GROQ_BASE_URL}/models`, {
    method: "GET",
    headers: {
      Authorization: `Bearer ${apiKey}`,
    },
  });

  if (!response.ok) {
    let message = response.statusText || "Errore sconosciuto";

    try {
      const data = await response.json();
      message = data?.error?.message || message;
    } catch {
      // Corpo non leggibile: resta il messaggio di stato.
    }

    throw new Error(message);
  }

  return response.json();
}
