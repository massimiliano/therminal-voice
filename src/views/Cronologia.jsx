import { useEffect, useMemo, useRef, useState } from "react";
import { IconCopy, IconSearch, IconStar, IconTrash } from "../components/icons";
import { useI18n } from "../i18n/useI18n";
import {
  formatClock,
  formatDate,
  formatDictation,
  formatNumber,
  formatSpan,
  startOfDay,
} from "../lib/format";
import {
  clearHistoryEntries,
  copyHistoryText,
  deleteHistoryEntry,
  updateHistoryFavorite,
} from "../lib/history";
import { useHistoryStore } from "../stores/historyStore";

/// Quante dettature si disegnano per volta. La cronologia vera ne ha migliaia:
/// disegnarle tutte farebbe aspettare l'apertura della finestra per un elenco
/// che quasi nessuno scorre oltre la prima schermata.
const BATCH = 60;

const DAY_MS = 24 * 60 * 60 * 1000;
/// Oltre una settimana l'inchiostro si schiarisce.
const OLD_AFTER = 7 * DAY_MS;

/// La striscia del giorno: una barra per dettatura, nel punto della giornata in
/// cui e stata fatta, alta quanto e durata.
///
/// Non e un ornamento. Risponde a due domande che l'elenco da solo non
/// risponde: quando ho dettato, quel giorno, e quanto a lungo ogni volta.
function DayStrip({ day, entries, label }) {
  return (
    <svg
      className="tv-strip"
      viewBox="0 0 1440 28"
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
    >
      {[360, 720, 1080].map((minute) => (
        <line
          key={minute}
          x1={minute}
          x2={minute}
          y1="22"
          y2="28"
          stroke="currentColor"
          strokeWidth="1"
          opacity="0.35"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      <line
        x1="0"
        x2="1440"
        y1="27.5"
        y2="27.5"
        stroke="currentColor"
        strokeWidth="1"
        opacity="0.35"
        vectorEffect="non-scaling-stroke"
      />
      {entries.map((entry) => {
        const minute = (entry.createdAt - day) / 60000;
        const seconds = Math.max(1, entry.recordingMs / 1000);
        // Radice quadrata: dieci secondi e un minuto devono distinguersi, ma
        // una dettatura da due minuti non deve schiacciare tutte le altre.
        const height = Math.min(26, 4 + Math.sqrt(seconds) * 2.9);

        return (
          <rect
            key={entry.id}
            x={Math.min(1437, Math.max(0, minute - 1.5))}
            y={27 - height}
            width="3"
            height={height}
            fill="currentColor"
          />
        );
      })}
    </svg>
  );
}

function Highlighted({ text, query }) {
  if (!query) {
    return text;
  }

  const lower = text.toLowerCase();
  const parts = [];
  let from = 0;
  let at = lower.indexOf(query, from);

  while (at !== -1) {
    if (at > from) {
      parts.push(text.slice(from, at));
    }
    parts.push(<mark key={at}>{text.slice(at, at + query.length)}</mark>);
    from = at + query.length;
    at = lower.indexOf(query, from);
  }

  parts.push(text.slice(from));
  return parts;
}

function Entry({ entry, query, fresh, uiLanguage, t }) {
  const patch = useHistoryStore((state) => state.patch);
  const remove = useHistoryStore((state) => state.remove);
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [failed, setFailed] = useState("");

  // Tre righe bastano a riconoscere una frase. Mentre si cerca si vede tutto,
  // altrimenti quello che la ricerca ha trovato potrebbe stare nella parte
  // nascosta.
  const long = entry.text.length > 260;
  const clamped = long && !expanded && !query;
  const old = Date.now() - entry.createdAt > OLD_AFTER;

  const copy = async () => {
    try {
      await copyHistoryText(entry.text);
      setCopied(true);
      setFailed("");
      window.setTimeout(() => setCopied(false), 1600);
    } catch (error) {
      setFailed(error?.message || t("history.copyFailed"));
    }
  };

  const toggleFavorite = async () => {
    const favorite = !entry.favorite;
    patch(entry.id, { favorite });

    try {
      await updateHistoryFavorite(entry.id, favorite);
    } catch {
      patch(entry.id, { favorite: !favorite });
    }
  };

  const destroy = async () => {
    try {
      await deleteHistoryEntry(entry.id);
      remove(entry.id);
    } catch (error) {
      setFailed(error?.message || t("history.deleteFailed"));
      setConfirming(false);
    }
  };

  return (
    <li
      className="tv-entry"
      data-age={old ? "old" : "recent"}
      data-fresh={fresh ? "true" : undefined}
    >
      <div>
        <span className="tv-entry-time">
          {formatClock(entry.createdAt, uiLanguage)}
          {entry.favorite ? <IconStar filled size={12} /> : null}
          {entry.favorite ? <span className="tv-visually-hidden">{t("history.favorite")}</span> : null}
        </span>
        <span className="tv-entry-meta">
          {formatDictation(entry.recordingMs)} · {t("history.words", { count: entry.wordCount })}
        </span>
      </div>

      <div>
        <p className="tv-entry-text" data-clamped={clamped ? "true" : undefined}>
          <Highlighted text={entry.text} query={query} />
        </p>
        {long && !query ? (
          <button type="button" className="tv-more" onClick={() => setExpanded((now) => !now)}>
            {expanded ? t("history.showLess") : t("history.showAll")}
          </button>
        ) : null}
        {failed ? (
          <p className="tv-note" data-tone="error" role="alert">
            {failed}
          </p>
        ) : null}
      </div>

      <div className="tv-entry-actions" data-keep={copied || confirming ? "true" : undefined}>
        {copied ? (
          <span className="tv-copied" role="status">
            {t("history.copied")}
          </span>
        ) : null}
        {confirming ? (
          <>
            <button type="button" className="tv-btn" data-kind="primary" autoFocus onClick={destroy}>
              {t("history.confirmDelete")}
            </button>
            <button type="button" className="tv-btn" onClick={() => setConfirming(false)}>
              {t("common.cancel")}
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              className="tv-icon-btn"
              title={t("history.copy")}
              aria-label={t("history.copy")}
              onClick={copy}
            >
              <IconCopy />
            </button>
            <button
              type="button"
              className="tv-icon-btn"
              data-on={entry.favorite ? "true" : undefined}
              aria-pressed={entry.favorite}
              title={entry.favorite ? t("history.unfavorite") : t("history.makeFavorite")}
              aria-label={entry.favorite ? t("history.unfavorite") : t("history.makeFavorite")}
              onClick={toggleFavorite}
            >
              <IconStar filled={entry.favorite} />
            </button>
            <button
              type="button"
              className="tv-icon-btn"
              title={t("history.delete")}
              aria-label={t("history.delete")}
              onClick={() => setConfirming(true)}
            >
              <IconTrash />
            </button>
          </>
        )}
      </div>
    </li>
  );
}

/// Cosa fare quando non c'e ancora niente: se l'app non puo dettare, i passi
/// per metterla in grado; se puo, come si detta.
function Empty({ readiness, go, t }) {
  const missing = new Set(readiness.issues.map((issue) => issue.kind));
  const needsKey = missing.has("key");
  const needsPermission =
    missing.has("inputMonitoring") ||
    missing.has("accessibility") ||
    missing.has("microphone") ||
    missing.has("listener");

  if (!needsKey && !needsPermission) {
    return (
      <div className="tv-empty">
        <h2>{t("history.emptyTitle")}</h2>
        <p>{t("history.emptyBody")}</p>
      </div>
    );
  }

  return (
    <div className="tv-empty">
      <h2>{t("history.setupTitle")}</h2>
      <p>{t("history.setupBody")}</p>
      <ol className="tv-steps">
        <li data-done={needsKey ? "false" : "true"}>
          <span>{t("history.stepKey")}</span>
          {needsKey ? (
            <button type="button" className="tv-btn" data-kind="primary" onClick={() => go("engine")}>
              {t("history.openEngine")}
            </button>
          ) : null}
        </li>
        <li data-done={needsPermission ? "false" : "true"}>
          <span>{t("history.stepPermissions")}</span>
          {needsPermission ? (
            <button
              type="button"
              className="tv-btn"
              data-kind={needsKey ? undefined : "primary"}
              onClick={() => go("general")}
            >
              {t("history.openGeneral")}
            </button>
          ) : null}
        </li>
        <li data-done="false">
          <span>{t("history.stepTry")}</span>
        </li>
      </ol>
    </div>
  );
}

function Cronologia({ readiness, go }) {
  const { t, uiLanguage } = useI18n();
  const entries = useHistoryStore((state) => state.entries);
  const hydrated = useHistoryStore((state) => state.hydrated);
  const error = useHistoryStore((state) => state.error);
  const freshIds = useHistoryStore((state) => state.freshIds);
  const clear = useHistoryStore((state) => state.clear);

  const [search, setSearch] = useState("");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [limit, setLimit] = useState(BATCH);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const searchRef = useRef(null);
  const sentinelRef = useRef(null);
  const scrollRef = useRef(null);

  const query = search.trim().toLowerCase();

  const matching = useMemo(
    () =>
      entries.filter(
        (entry) =>
          (!favoritesOnly || entry.favorite) && (!query || entry.text.toLowerCase().includes(query)),
      ),
    [entries, favoritesOnly, query],
  );

  // Cambiando filtro si riparte dall'alto, con il primo blocco.
  useEffect(() => {
    setLimit(BATCH);
    scrollRef.current?.scrollTo({ top: 0 });
  }, [favoritesOnly, query]);

  useEffect(() => {
    const sentinel = sentinelRef.current;
    if (!sentinel) {
      return undefined;
    }

    const observer = new IntersectionObserver(
      (hits) => {
        if (hits.some((hit) => hit.isIntersecting)) {
          setLimit((current) => current + BATCH);
        }
      },
      { root: scrollRef.current, rootMargin: "600px" },
    );

    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [matching.length]);

  // Cmd+F porta alla ricerca, come in ogni finestra che ha un elenco.
  useEffect(() => {
    const onKey = (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };

    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const days = useMemo(() => {
    // La striscia di un giorno mostra tutte le dettature di quel giorno che
    // passano il filtro, anche quelle non ancora disegnate nell'elenco.
    const whole = new Map();
    for (const entry of matching) {
      const day = startOfDay(entry.createdAt);
      if (!whole.has(day)) {
        whole.set(day, []);
      }
      whole.get(day).push(entry);
    }

    const shown = new Map();
    for (const entry of matching.slice(0, limit)) {
      const day = startOfDay(entry.createdAt);
      if (!shown.has(day)) {
        shown.set(day, []);
      }
      shown.get(day).push(entry);
    }

    return [...shown.entries()].map(([day, visible]) => ({
      day,
      visible,
      all: whole.get(day),
    }));
  }, [limit, matching]);

  const totals = useMemo(
    () => ({
      count: matching.length,
      words: matching.reduce((sum, entry) => sum + entry.wordCount, 0),
      spoken: matching.reduce((sum, entry) => sum + entry.recordingMs, 0),
    }),
    [matching],
  );

  const today = startOfDay(Date.now());
  const dayName = (day) => {
    if (day === today) {
      return t("history.today");
    }
    if (day === today - DAY_MS) {
      return t("history.yesterday");
    }
    return formatDate(day, uiLanguage);
  };

  const filtering = Boolean(query) || favoritesOnly;

  const emptyAll = async () => {
    try {
      await clearHistoryEntries();
      clear();
    } finally {
      setConfirmingClear(false);
    }
  };

  return (
    <>
      <header className="tv-view-head">
        <h1 className="tv-title">{t("nav.history")}</h1>
      </header>

      {confirmingClear ? (
        <div className="tv-tools" role="group" aria-label={t("history.clear")}>
          <span>
            {t("history.clearQuestion", {
              count: entries.length,
              n: formatNumber(entries.length, uiLanguage),
            })}
          </span>
          <button type="button" className="tv-btn" data-kind="primary" autoFocus onClick={emptyAll}>
            {t("history.clearConfirm")}
          </button>
          <button type="button" className="tv-btn" onClick={() => setConfirmingClear(false)}>
            {t("common.cancel")}
          </button>
        </div>
      ) : entries.length === 0 ? null : (
        <div className="tv-tools">
          <div className="tv-search">
            <IconSearch />
            <input
              ref={searchRef}
              className="tv-field"
              type="search"
              value={search}
              placeholder={t("history.searchPlaceholder")}
              aria-label={t("history.searchPlaceholder")}
              onChange={(event) => setSearch(event.target.value)}
            />
          </div>
          <button
            type="button"
            className="tv-btn"
            aria-pressed={favoritesOnly}
            data-pressed={favoritesOnly ? "true" : undefined}
            onClick={() => setFavoritesOnly((now) => !now)}
          >
            <IconStar filled={favoritesOnly} size={14} />
            {t("history.favoritesOnly")}
          </button>
          <span style={{ flex: 1 }} />
          <button type="button" className="tv-btn" onClick={() => setConfirmingClear(true)}>
            {t("history.clear")}
          </button>
        </div>
      )}

      <div className="tv-scroll" ref={scrollRef}>
        {error ? (
          <p className="tv-note" data-tone="error" role="alert">
            {t("history.loadFailed")} {error}
          </p>
        ) : null}

        {!hydrated ? (
          <p className="tv-note" role="status">
            {t("common.loading")}
          </p>
        ) : null}

        {hydrated && entries.length === 0 && !error ? (
          <Empty readiness={readiness} go={go} t={t} />
        ) : null}

        {hydrated && entries.length > 0 && matching.length === 0 ? (
          <div className="tv-empty">
            <h2>
              {query ? t("history.noMatch", { query: search.trim() }) : t("history.noFavorites")}
            </h2>
            <p>{query ? t("history.noMatchBody") : t("history.noFavoritesBody")}</p>
          </div>
        ) : null}

        {days.map(({ day, visible, all }, index) => (
          <section key={day} aria-label={dayName(day)}>
            <div className="tv-day">
              <div className="tv-day-name">
                {dayName(day)}
                <span className="tv-day-count">
                  {t("history.dictations", { count: all.length })} ·{" "}
                  {formatSpan(all.reduce((sum, entry) => sum + entry.recordingMs, 0))}
                </span>
              </div>
              <div>
                <DayStrip
                  day={day}
                  entries={all}
                  label={t("history.stripLabel", { count: all.length, day: dayName(day) })}
                />
                {index === 0 ? (
                  <div className="tv-strip-hours" aria-hidden="true">
                    <span>00</span>
                    <span>06</span>
                    <span>12</span>
                    <span>18</span>
                    <span>24</span>
                  </div>
                ) : null}
              </div>
            </div>
            <ol className="tv-roll">
              {visible.map((entry) => (
                <Entry
                  key={entry.id}
                  entry={entry}
                  query={query}
                  fresh={freshIds.has(entry.id)}
                  uiLanguage={uiLanguage}
                  t={t}
                />
              ))}
            </ol>
          </section>
        ))}

        {matching.length > limit ? <div ref={sentinelRef} style={{ height: 1 }} /> : null}
      </div>

      {entries.length > 0 ? (
        <footer className="tv-total">
          <span className="tv-total-label">
            {filtering ? t("history.totalFound") : t("history.total")}
          </span>
          <span className="tv-leader" aria-hidden="true" />
          <span className="tv-total-figures">
            <span>
              <b>{formatNumber(totals.count, uiLanguage)}</b> {t("history.unitDictations", { count: totals.count })}
            </span>
            <span>
              <b>{formatSpan(totals.spoken)}</b> {t("history.unitSpoken")}
            </span>
            <span>
              <b>{formatNumber(totals.words, uiLanguage)}</b> {t("history.unitWords", { count: totals.words })}
            </span>
          </span>
        </footer>
      ) : null}
    </>
  );
}

export default Cronologia;
