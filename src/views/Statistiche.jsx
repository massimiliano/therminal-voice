import { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Group } from "../components/ui";
import { useI18n } from "../i18n/useI18n";
import {
  formatNumber,
  formatShortDate,
  formatSpan,
  formatWait,
  localeOf,
  startOfWeek,
} from "../lib/format";
import { useHistoryStore } from "../stores/historyStore";
import { useStatsStore } from "../stores/statsStore";

const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
const WEEKS = 8;
/// A quante parole al minuto si scrive sulla tastiera, per stimare il tempo
/// risparmiato. E una convenzione, e la vista lo dice.
const TYPING_WPM = 40;

function median(values) {
  if (!values.length) {
    return null;
  }

  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor((sorted.length - 1) / 2)];
}

function Statistiche() {
  const { t, uiLanguage } = useI18n();
  const entries = useHistoryStore((state) => state.entries);
  const resetAt = useStatsStore((state) => state.resetAt);
  const reload = useStatsStore((state) => state.reload);
  const [confirming, setConfirming] = useState(false);

  const stats = useMemo(() => {
    const counted = entries.filter((entry) => entry.createdAt > (resetAt || 0));
    const words = counted.reduce((sum, entry) => sum + entry.wordCount, 0);
    const spoken = counted.reduce((sum, entry) => sum + entry.recordingMs, 0);
    // L'attesa esiste solo per le dettature fatte dalla 0.2.0 in poi: prima
    // non veniva registrata, e contare gli zeri darebbe una mediana falsa.
    const waits = counted.filter((entry) => entry.transcriptionMs > 0).map((entry) => entry.transcriptionMs);
    const typing = (words / TYPING_WPM) * 60000;
    const waited = waits.reduce((sum, wait) => sum + wait, 0);

    const since = counted.length ? counted[counted.length - 1].createdAt : null;

    const thisWeek = startOfWeek(Date.now());
    const weeks = Array.from({ length: WEEKS }, (_, index) => {
      const start = thisWeek - index * WEEK_MS;
      const inWeek = counted.filter(
        (entry) => entry.createdAt >= start && entry.createdAt < start + WEEK_MS,
      );

      return {
        start,
        count: inWeek.length,
        words: inWeek.reduce((sum, entry) => sum + entry.wordCount, 0),
        spoken: inWeek.reduce((sum, entry) => sum + entry.recordingMs, 0),
      };
    });

    return {
      count: counted.length,
      words,
      spoken,
      speed: spoken ? Math.round((words / spoken) * 60000) : 0,
      wait: median(waits),
      waitCount: waits.length,
      saved: Math.max(0, typing - spoken - waited),
      since,
      weeks,
      maxWords: Math.max(1, ...weeks.map((week) => week.words)),
    };
  }, [entries, resetAt]);

  const reset = async () => {
    try {
      await invoke("reset_usage_stats");
      await reload();
    } finally {
      setConfirming(false);
    }
  };

  const sinceLabel = stats.since
    ? new Intl.DateTimeFormat(localeOf(uiLanguage), { dateStyle: "long" }).format(new Date(stats.since))
    : null;

  const lines = [
    { label: t("stats.dictations"), value: formatNumber(stats.count, uiLanguage) },
    { label: t("stats.words"), value: formatNumber(stats.words, uiLanguage) },
    { label: t("stats.spoken"), value: formatSpan(stats.spoken) },
    {
      label: t("stats.speed"),
      value: stats.speed ? t("stats.speedValue", { n: formatNumber(stats.speed, uiLanguage) }) : t("stats.none"),
    },
    {
      label: t("stats.wait"),
      note: t("stats.waitNote", { count: stats.waitCount, n: formatNumber(stats.waitCount, uiLanguage) }),
      value: stats.wait === null ? t("stats.none") : formatWait(stats.wait, uiLanguage),
    },
    {
      label: t("stats.saved"),
      note: t("stats.savedNote", { wpm: TYPING_WPM }),
      value: formatSpan(stats.saved),
    },
  ];

  return (
    <>
      <header className="tv-view-head">
        <div>
          <h1 className="tv-title">{t("nav.stats")}</h1>
          <p className="tv-lede">
            {sinceLabel ? t("stats.since", { date: sinceLabel }) : t("stats.empty")}
          </p>
        </div>
      </header>

      <div className="tv-scroll">
        <Group>
          <ul className="tv-ledger">
            {lines.map((line) => (
              <li key={line.label}>
                <div className="tv-ledger-line">
                  <span>{line.label}</span>
                  <span className="tv-leader" aria-hidden="true" />
                  <span className="tv-ledger-value">{line.value}</span>
                </div>
                {line.note ? <span className="tv-ledger-note">{line.note}</span> : null}
              </li>
            ))}
          </ul>
        </Group>

        <Group title={t("stats.weeks")}>
          <table className="tv-table">
            <thead>
              <tr>
                <th scope="col">{t("stats.weekOf")}</th>
                <th scope="col">{t("stats.dictations")}</th>
                <th scope="col">{t("stats.words")}</th>
                <th scope="col">{t("stats.spokenShort")}</th>
                <th scope="col" className="tv-bar-cell">
                  <span className="tv-visually-hidden">{t("stats.wordsBar")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {stats.weeks.map((week, index) => (
                <tr key={week.start}>
                  <td>{index === 0 ? t("stats.thisWeek") : formatShortDate(week.start, uiLanguage)}</td>
                  <td>{formatNumber(week.count, uiLanguage)}</td>
                  <td>{formatNumber(week.words, uiLanguage)}</td>
                  <td>{formatSpan(week.spoken)}</td>
                  <td className="tv-bar-cell">
                    {week.words ? (
                      <span
                        className="tv-bar"
                        style={{ width: `${(week.words / stats.maxWords) * 100}%` }}
                      />
                    ) : null}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Group>

        <Group title={t("stats.restart")} note={t("stats.restartNote")}>
          {confirming ? (
            <div className="tv-inline">
              <span>{t("stats.restartQuestion")}</span>
              <button type="button" className="tv-btn" data-kind="primary" autoFocus onClick={reset}>
                {t("stats.restartConfirm")}
              </button>
              <button type="button" className="tv-btn" onClick={() => setConfirming(false)}>
                {t("common.cancel")}
              </button>
            </div>
          ) : (
            <button
              type="button"
              className="tv-btn"
              disabled={stats.count === 0}
              onClick={() => setConfirming(true)}
            >
              {t("stats.restartAction")}
            </button>
          )}
        </Group>
      </div>
    </>
  );
}

export default Statistiche;
