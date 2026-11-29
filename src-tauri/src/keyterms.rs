//! Termini da proporre, presi da quello che l'utente ha gia dettato.
//!
//! La lista dei termini da riconoscere si scrive a mano, e a mano ci finiscono
//! solo i nomi che vengono in mente. Quelli che uno usa davvero stanno nella sua
//! cronologia: sono le parole che compaiono con la maiuscola a meta frase, piu
//! volte, e quasi mai in minuscolo.
//!
//! Non e un correttore. Trova i nomi che il modello scrive gia, e che vale la
//! pena fissare perche li scriva sempre allo stesso modo. Un nome che il
//! modello sbaglia sempre non compare qui: quello va aggiunto a mano.

use std::collections::HashMap;

/// Sotto queste occorrenze un nome puo essere un caso.
const MIN_COUNT: usize = 3;

/// Limite del servizio per un singolo termine.
const MAX_TERM_CHARS: usize = 50;

/// Parole che un modello scrive volentieri con la maiuscola anche a meta frase,
/// e che non sono nomi.
const NOT_NAMES: &[&str] = &["sì", "no", "ok", "okay", "io", "poi", "allora", "quindi", "però", "ecco"];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Suggestion {
    pub term: String,
    pub count: usize,
}

/// Toglie la punteggiatura attorno a una parola, lasciando quella dentro:
/// "Next.js," diventa "Next.js", "(McDonald's" diventa "McDonald's".
fn clean(token: &str) -> &str {
    token.trim_matches(|c: char| !c.is_alphanumeric())
}

fn ends_a_sentence(token: &str) -> bool {
    let token = token.trim_end_matches(|c| matches!(c, '"' | '\'' | '»' | '”' | ')'));
    token.ends_with(['.', '!', '?', '…', ':'])
}

/// Vero se dopo questa parola c'e una virgola o altra punteggiatura: due nomi
/// separati da una virgola sono due nomi, non un nome in due parole.
fn breaks_a_name(token: &str) -> bool {
    token
        .chars()
        .last()
        .is_some_and(|c| !c.is_alphanumeric())
}

/// "API", "IVA", "ISO": sigle di tre lettere, tutte maiuscole. Il modello le
/// scrive giuste da solo, e in una lista di nomi propri sono solo rumore. Una
/// sigla piu lunga, come il nome di un ente, resta.
fn is_short_acronym(term: &str) -> bool {
    !term.contains(' ')
        && term.chars().count() <= 3
        && term.chars().all(|c| c.is_uppercase() || c.is_ascii_digit())
}

fn looks_like_a_name(word: &str) -> bool {
    let mut chars = word.chars();

    chars.next().is_some_and(|first| first.is_uppercase())
        && word.chars().count() >= 3
        && word.chars().count() <= MAX_TERM_CHARS
}

/// I nomi propri piu frequenti nei testi, esclusi quelli gia in lista.
pub fn suggest(texts: &[String], existing: &[String], limit: usize) -> Vec<Suggestion> {
    // Primo giro: quante volte ogni parola compare in minuscolo. Serve a
    // distinguere "Vercel", che in minuscolo non c'e mai, da "Allora", che e
    // una parola qualunque finita con la maiuscola dopo due punti.
    let mut lowercase: HashMap<String, usize> = HashMap::new();

    for text in texts {
        for token in text.split_whitespace() {
            let word = clean(token);
            if word.chars().next().is_some_and(|first| first.is_lowercase()) {
                *lowercase.entry(word.to_lowercase()).or_default() += 1;
            }
        }
    }

    let is_common = |word: &str| {
        let lower = word.to_lowercase();
        NOT_NAMES.contains(&lower.as_str()) || lowercase.get(&lower).copied().unwrap_or(0) > 0
    };

    // Secondo giro: le sequenze di parole con la maiuscola, come unita. "Claude
    // Code" conta come "Claude Code", non come un "Claude" e un "Code".
    //
    // Quelle a meta frase sono prove: li la maiuscola l'ha messa chi scrive.
    // Quelle che cominciano una frase si tengono da parte, perche la prima
    // parola ha la maiuscola comunque.
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut at_sentence_start: Vec<Vec<String>> = Vec::new();

    let mut close = |run: &mut Vec<&str>, at_start: bool| {
        if !run.is_empty() && run.len() <= 4 {
            if at_start {
                at_sentence_start.push(run.iter().map(|word| word.to_string()).collect());
            } else if run.len() <= 3 {
                *names.entry(run.join(" ")).or_default() += 1;
            }
        }

        run.clear();
    };

    for text in texts {
        let mut run: Vec<&str> = Vec::new();
        let mut run_at_start = false;
        let mut sentence_start = true;

        for token in text.split_whitespace() {
            let word = clean(token);

            if looks_like_a_name(word) {
                if run.is_empty() {
                    run_at_start = sentence_start;
                }
                run.push(word);

                if breaks_a_name(token) {
                    close(&mut run, run_at_start);
                }
            } else {
                close(&mut run, run_at_start);
            }

            sentence_start = ends_a_sentence(token);
        }

        close(&mut run, run_at_start);
    }

    // Terzo giro: le sequenze di inizio frase, lette alla luce delle prove.
    // "Claude Code ha fatto" vale intero se "Claude Code" esiste gia a meta
    // frase. "Apri Claude Code" vale come "Claude Code" per la stessa ragione,
    // e "Poi Vercel" vale come "Vercel" perche "poi" e una parola qualunque.
    // Una sequenza che non trova nessuna conferma non conta: una parola sola a
    // inizio frase non dice se e un nome.
    for run in at_sentence_start {
        let whole = run.join(" ");
        let rest = run[1..].join(" ");

        if run.len() <= 3 && names.contains_key(&whole) {
            *names.entry(whole).or_default() += 1;
        } else if !rest.is_empty()
            && run.len() <= 4
            && (names.contains_key(&rest) || is_common(&run[0]))
        {
            *names.entry(rest).or_default() += 1;
        }
    }

    let known: Vec<String> = existing.iter().map(|term| term.to_lowercase()).collect();

    let mut found: Vec<Suggestion> = names
        .into_iter()
        .filter(|(term, count)| {
            *count >= MIN_COUNT
                && !known.contains(&term.to_lowercase())
                && !is_short_acronym(term)
                // Una parola sola deve essere un nome a tutti gli effetti. In
                // una sequenza basta che non siano tutte parole comuni.
                && !term.split(' ').all(|word| is_common(word))
        })
        .map(|(term, count)| Suggestion { term, count })
        .collect();

    // Prima i piu frequenti; a parita, in ordine alfabetico, cosi il risultato
    // non cambia da una chiamata all'altra.
    found.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.term.cmp(&b.term)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    }

    fn terms(found: &[Suggestion]) -> Vec<&str> {
        found.iter().map(|s| s.term.as_str()).collect()
    }

    #[test]
    fn un_nome_ripetuto_a_meta_frase_viene_proposto() {
        let found = suggest(
            &texts(&[
                "Fai il deploy su Vercel e controlla.",
                "Il dominio sta su Vercel, non altrove.",
                "Guarda i log di Vercel per favore.",
            ]),
            &[],
            10,
        );

        assert_eq!(found, vec![Suggestion { term: "Vercel".into(), count: 3 }]);
    }

    #[test]
    fn un_nome_in_due_parole_resta_intero() {
        let found = suggest(
            &texts(&[
                "Apri Claude Code e riprova.",
                "Con Claude Code si fa prima.",
                "Ho chiesto a Claude Code di rifarlo.",
            ]),
            &[],
            10,
        );

        assert_eq!(terms(&found), vec!["Claude Code"]);
    }

    /// A inizio frase la maiuscola non dice niente: "Allora" e "Poi" non
    /// diventano nomi, e non si attaccano al nome che li segue.
    #[test]
    fn la_maiuscola_di_inizio_frase_non_conta() {
        let found = suggest(
            &texts(&[
                "Allora apri il file. Poi Vercel lo rilegge.",
                "Allora rifai tutto. Poi Vercel lo pubblica.",
                "Allora va bene. Poi Vercel lo mostra, e poi basta, allora.",
            ]),
            &[],
            10,
        );

        assert_eq!(terms(&found), vec!["Vercel"]);
    }

    /// Una parola qualunque finita con la maiuscola a meta frase, che altrove
    /// compare in minuscolo, non e un nome.
    #[test]
    fn una_parola_comune_con_la_maiuscola_non_e_un_nome() {
        let found = suggest(
            &texts(&[
                "Ha detto che Domani arriva.",
                "Dice sempre Domani e poi niente.",
                "Risponde Domani ogni volta, ma domani non viene mai.",
            ]),
            &[],
            10,
        );

        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn quello_che_e_gia_in_lista_non_si_ripropone() {
        let found = suggest(
            &texts(&["Usa Groq qui.", "Poi usa Groq la.", "E ancora usa Groq dopo."]),
            &["groq".to_string()],
            10,
        );

        assert!(found.is_empty());
    }

    #[test]
    fn due_nomi_separati_da_una_virgola_restano_due() {
        let found = suggest(
            &texts(&[
                "Sentiamo sia Massimiliano, Beatrice che gli altri.",
                "Scrivi a Massimiliano, Beatrice lo sa gia.",
                "Chiama prima Massimiliano, Beatrice dopo.",
            ]),
            &[],
            10,
        );

        assert_eq!(terms(&found), vec!["Beatrice", "Massimiliano"]);
    }

    /// Sui testi veri, da un file: per guardare cosa propone davvero.
    ///
    ///   sqlite3 -json cronologia.db "select text from history_entries" > testi.json
    ///   KEYTERMS_TEXTS=testi.json cargo test --lib keyterms::tests::sui_testi_veri -- --ignored --nocapture
    #[test]
    #[ignore = "legge un file indicato da KEYTERMS_TEXTS"]
    fn sui_testi_veri() {
        let path = std::env::var("KEYTERMS_TEXTS").expect("KEYTERMS_TEXTS");
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let texts: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get("text")?.as_str().map(str::to_string))
            .collect();
        let existing: Vec<String> = std::env::var("KEYTERMS_EXISTING")
            .unwrap_or_default()
            .split(',')
            .map(|term| term.trim().to_string())
            .filter(|term| !term.is_empty())
            .collect();

        for suggestion in suggest(&texts, &existing, 40) {
            println!("PROPOSTA  {:4}  {}", suggestion.count, suggestion.term);
        }
    }

    #[test]
    fn le_sigle_di_tre_lettere_restano_fuori() {
        let found = suggest(
            &texts(&[
                "Chiama la API e leggi la risposta della NASA.",
                "Serve la API nuova, come dice la NASA.",
                "Con la API vecchia la NASA non funziona.",
            ]),
            &[],
            10,
        );

        assert_eq!(terms(&found), vec!["NASA"]);
    }

    #[test]
    fn sotto_tre_volte_non_si_propone_niente() {
        let found = suggest(&texts(&["Parla con Tramontana.", "Apri Tramontana."]), &[], 10);

        assert!(found.is_empty());
    }
}
