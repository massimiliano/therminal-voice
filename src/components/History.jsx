import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  clearHistoryEntries,
  copyHistoryText,
  deleteHistoryEntry,
  listHistoryEntries,
  updateHistoryFavorite,
} from "../lib/history";
import { useI18n } from "../i18n/useI18n";

const PAGE_SIZE = 5;

function formatDateTime(timestamp) {
  return new Intl.DateTimeFormat("it-IT", {
    dateStyle: "short",
    timeStyle: "short",
  }).format(new Date(timestamp));
}

function formatDuration(ms) {
  const totalSeconds = Math.max(0, Math.round(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes.toString().padStart(2, "0")}:${seconds.toString().padStart(2, "0")}`;
}

function matchesSearch(entry, search) {
  if (!search) {
    return true;
  }

  return entry.text.toLowerCase().includes(search);
}

function History() {
  const { t, uiLanguage } = useI18n();
  const [entries, setEntries] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [search, setSearch] = useState("");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [copiedId, setCopiedId] = useState(null);
  const [currentPage, setCurrentPage] = useState(1);

  const loadEntries = useCallback(async () => {
    try {
      setLoading(true);
      setError("");
      const nextEntries = await listHistoryEntries();
      setEntries(nextEntries);
    } catch (nextError) {
      setError(nextError.message || t("errors.unableLoadHistory"));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    loadEntries();
  }, [loadEntries]);

  useEffect(() => {
    let unlisten;

    const bind = async () => {
      unlisten = await listen("history-updated", loadEntries);
    };

    bind();

    return () => {
      unlisten?.();
    };
  }, [loadEntries]);

  const filteredEntries = useMemo(() => {
    const normalizedSearch = search.trim().toLowerCase();

    return entries.filter((entry) => {
      if (favoritesOnly && !entry.favorite) {
        return false;
      }

      return matchesSearch(entry, normalizedSearch);
    });
  }, [entries, favoritesOnly, search]);

  const totalPages = Math.max(1, Math.ceil(filteredEntries.length / PAGE_SIZE));
  const startIndex = (currentPage - 1) * PAGE_SIZE;
  const pageEntries = filteredEntries.slice(startIndex, startIndex + PAGE_SIZE);

  useEffect(() => {
    setCurrentPage(1);
  }, [search, favoritesOnly]);

  useEffect(() => {
    if (currentPage > totalPages) {
      setCurrentPage(totalPages);
    }
  }, [currentPage, totalPages]);

  return (
    <div className="space-y-5">
      <div className="vp-card p-4">
        <div className="flex flex-wrap items-center gap-3">
          <div className="vp-input-shell min-w-[240px] flex-1 py-2.5">
            <input
              type="search"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder={t("history.searchPlaceholder")}
              className="vp-input"
            />
          </div>

          <button
            type="button"
            onClick={() => setFavoritesOnly((value) => !value)}
            className={favoritesOnly ? "vp-btn-primary" : "vp-btn-secondary"}
          >
            {t("settings.actions.favoritesOnly")}
          </button>

          <button
            type="button"
            onClick={async () => {
              if (!entries.length) {
                return;
              }

              if (!window.confirm(t("prompts.deleteHistoryAll"))) {
                return;
              }

              await clearHistoryEntries();
            }}
            className="vp-btn-secondary"
          >
            {t("settings.actions.deleteAll")}
          </button>
        </div>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-3 text-sm text-vp-muted">
          <span>
            {t("history.entriesCount", { count: filteredEntries.length })}
            {filteredEntries.length > 0 ? (
              <span className="ml-2 text-vp-muted/80">
                {t("history.showing", {
                  start: startIndex + 1,
                  end: Math.min(startIndex + PAGE_SIZE, filteredEntries.length),
                  count: filteredEntries.length,
                })}
              </span>
            ) : null}
          </span>
          <span>{t("history.favoritesPinned")}</span>
        </div>
      </div>

      {loading ? (
        <div className="vp-card px-4 py-6 text-sm text-vp-muted">{t("history.loading")}</div>
      ) : error ? (
        <div className="rounded-[24px] border border-vp-warning/40 bg-vp-warning/10 px-4 py-6 text-sm text-vp-warning">
          {error}
        </div>
      ) : filteredEntries.length === 0 ? (
        <div className="vp-card px-4 py-6 text-sm text-vp-muted">{t("history.empty")}</div>
      ) : (
        <div className="space-y-4">
          {pageEntries.map((entry) => (
            <details
              key={entry.id}
              className="overflow-hidden rounded-[24px] border border-vp-border/70 bg-[linear-gradient(180deg,rgba(7,17,19,0.72),rgba(14,26,29,0.9))]"
            >
              <summary className="flex cursor-pointer list-none flex-col gap-4 px-4 py-4 lg:flex-row lg:items-start lg:justify-between">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2 text-[11px] uppercase tracking-[0.2em] text-vp-muted">
                    <span>
                      {new Intl.DateTimeFormat(uiLanguage === "en" ? "en-GB" : "it-IT", {
                        dateStyle: "short",
                        timeStyle: "short",
                      }).format(new Date(entry.createdAt))}
                    </span>
                    {entry.favorite ? (
                      <span className="rounded-full border border-vp-accent/30 bg-vp-accent/12 px-2 py-1 text-vp-accent-bright">
                        {t("history.favoriteBadge")}
                      </span>
                    ) : null}
                  </div>
                  <p className="mt-3 line-clamp-2 text-sm leading-7 text-vp-text">{entry.text}</p>
                </div>

                <div className="flex shrink-0 flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={async (event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      await updateHistoryFavorite(entry.id, !entry.favorite);
                    }}
                    className={entry.favorite ? "vp-btn-primary" : "vp-btn-secondary"}
                  >
                    {entry.favorite ? t("history.unfavorite") : t("history.favorite")}
                  </button>

                  <button
                    type="button"
                    onClick={async (event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      await copyHistoryText(entry.text);
                      setCopiedId(entry.id);
                      window.setTimeout(() => {
                        setCopiedId((currentId) => (currentId === entry.id ? null : currentId));
                      }, 1500);
                    }}
                    className="vp-btn-secondary"
                  >
                    {copiedId === entry.id ? t("common.copied") : t("common.copy")}
                  </button>

                  <button
                    type="button"
                    onClick={async (event) => {
                      event.preventDefault();
                      event.stopPropagation();

                      if (!window.confirm(t("prompts.deleteHistoryEntry"))) {
                        return;
                      }

                      await deleteHistoryEntry(entry.id);
                    }}
                    className="vp-btn-secondary"
                  >
                    {t("common.delete")}
                  </button>
                </div>
              </summary>

              <div className="border-t border-vp-border/70 px-4 py-4">
                <div className="mb-4 flex flex-wrap gap-2">
                  <span className="vp-pill">{t("history.words", { count: entry.wordCount })}</span>
                  <span className="vp-pill">{t("history.rec", { duration: formatDuration(entry.recordingMs) })}</span>
                  <span className="vp-pill">{t("history.trans", { duration: formatDuration(entry.transcriptionMs) })}</span>
                  <span className="vp-pill">{t("history.rewrite", { duration: formatDuration(entry.rewriteMs) })}</span>
                </div>
                <p className="whitespace-pre-wrap text-sm leading-7 text-vp-text">{entry.text}</p>
              </div>
            </details>
          ))}

          {totalPages > 1 ? (
            <div className="vp-card flex items-center justify-between gap-3 px-4 py-3 text-sm text-vp-muted">
              <span>{t("history.page", { current: currentPage, total: totalPages })}</span>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setCurrentPage((value) => Math.max(1, value - 1))}
                  disabled={currentPage === 1}
                  className="vp-btn-secondary disabled:cursor-not-allowed disabled:opacity-40"
                >
                  {t("common.previous")}
                </button>
                <button
                  type="button"
                  onClick={() => setCurrentPage((value) => Math.min(totalPages, value + 1))}
                  disabled={currentPage === totalPages}
                  className="vp-btn-secondary disabled:cursor-not-allowed disabled:opacity-40"
                >
                  {t("common.next")}
                </button>
              </div>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}

export default History;
