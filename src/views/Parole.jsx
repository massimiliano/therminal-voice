import { useMemo, useState } from "react";
import { Group, Row, Switch } from "../components/ui";
import { useI18n } from "../i18n/useI18n";
import { suggestKeyterms } from "../lib/scribe";
import { useSettingsStore } from "../stores/settingsStore";

/// Gli stessi limiti che applica il lato nativo in config.rs: cento termini,
/// mille caratteri in tutto, cinquanta per termine. Qui servono solo a dirlo
/// prima, invece di lasciare che i termini in piu spariscano in silenzio.
const MAX_TERMS = 100;
const MAX_CHARS = 1000;
const MAX_TERM_CHARS = 50;

function measure(raw) {
  const terms = [];
  let chars = 0;
  let dropped = 0;

  for (const candidate of raw.split(/[\n,;]/)) {
    const term = candidate.trim().replace(/\s+/g, " ");
    if (!term) {
      continue;
    }

    const known = terms.some((existing) => existing.toLowerCase() === term.toLowerCase());
    if (known) {
      continue;
    }

    if (term.length > MAX_TERM_CHARS || terms.length >= MAX_TERMS || chars + term.length > MAX_CHARS) {
      dropped += 1;
      continue;
    }

    chars += term.length;
    terms.push(term);
  }

  return { count: terms.length, chars, dropped };
}

function Parole({ readiness }) {
  const { t } = useI18n();
  const keyterms = useSettingsStore((state) => state.keyterms);
  const setKeyterms = useSettingsStore((state) => state.setKeyterms);
  const cleanFillers = useSettingsStore((state) => state.cleanFillers);
  const setCleanFillers = useSettingsStore((state) => state.setCleanFillers);

  // null finche non si e cercato: una lista vuota dopo aver cercato vuol dire
  // "niente da proporre", ed e una risposta diversa da "non ho ancora guardato".
  const [suggestions, setSuggestions] = useState(null);
  const [searching, setSearching] = useState(false);

  const usage = useMemo(() => measure(keyterms), [keyterms]);
  const groq = readiness.engine === "groq";

  const suggest = async () => {
    setSearching(true);

    try {
      setSuggestions(await suggestKeyterms(keyterms));
    } catch {
      setSuggestions([]);
    } finally {
      setSearching(false);
    }
  };

  const add = (term) => {
    const current = keyterms.replace(/\s+$/, "");
    setKeyterms(current ? `${current}\n${term}` : term);
    setSuggestions((list) => list.filter((item) => item.term !== term));
  };

  return (
    <>
      <header className="tv-view-head">
        <div>
          <h1 className="tv-title">{t("nav.words")}</h1>
          <p className="tv-lede">{t("words.lede")}</p>
        </div>
      </header>

      <div className="tv-scroll">
        <Group>
          <Row label={t("words.terms")} hint={t("words.termsHint")} htmlFor="tv-keyterms">
            <textarea
              id="tv-keyterms"
              className="tv-textarea"
              value={keyterms}
              spellCheck={false}
              placeholder={t("words.termsPlaceholder")}
              aria-describedby="tv-keyterms-usage"
              onChange={(event) => setKeyterms(event.target.value)}
            />
            <p className="tv-note tv-mono" id="tv-keyterms-usage">
              {t("words.usage", { count: usage.count, chars: usage.chars })}
            </p>
            {usage.dropped > 0 ? (
              <p className="tv-note" data-tone="error" role="status">
                {t("words.dropped", { count: usage.dropped })}
              </p>
            ) : null}
            {groq ? <p className="tv-note">{t("words.groqNote")}</p> : null}
          </Row>

          <Row label={t("words.fromHistory")} hint={t("words.fromHistoryHint")}>
            <button type="button" className="tv-btn" disabled={searching} onClick={suggest}>
              {t("words.suggest")}
            </button>
            {suggestions !== null && suggestions.length === 0 ? (
              <p className="tv-note" role="status">
                {t("words.noSuggestions")}
              </p>
            ) : null}
            {suggestions?.length ? (
              <>
                <p className="tv-note">{t("words.suggestionsNote")}</p>
                <div className="tv-inline" style={{ marginTop: "0.5rem" }}>
                  {suggestions.map((suggestion) => (
                    <button
                      key={suggestion.term}
                      type="button"
                      className="tv-chip"
                      title={t("words.seen", { count: suggestion.count })}
                      onClick={() => add(suggestion.term)}
                    >
                      {suggestion.term}
                      <span className="tv-mono" aria-hidden="true">
                        {suggestion.count}
                      </span>
                    </button>
                  ))}
                </div>
              </>
            ) : null}
          </Row>
        </Group>

        <Group title={t("words.cleanup")}>
          <Row label={t("words.fillers")} hint={t("words.fillersHint")}>
            <Switch
              checked={cleanFillers}
              onChange={setCleanFillers}
              label={t("words.fillers")}
            />
            {groq ? <p className="tv-note">{t("words.fillersGroqNote")}</p> : null}
          </Row>
        </Group>
      </div>
    </>
  );
}

export default Parole;
