import { useEffect, useMemo } from "react";
import { listen } from "@tauri-apps/api/event";
import { useStatsStore } from "../stores/statsStore";
import { useI18n } from "../i18n/useI18n";

function formatDuration(ms) {
  const totalSeconds = Math.round(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;

  return `${minutes.toString().padStart(2, "0")}:${seconds.toString().padStart(2, "0")}`;
}

function Stats() {
  const { t } = useI18n();
  const {
    sessions,
    totalRecordingMs,
    totalWords,
    totalRewriteMs,
    totalTranscriptionMs,
    averageSpeed,
    estimatedTimeSaved,
    efficiency,
    resetStats,
    initialize,
    reload,
  } = useStatsStore((state) => ({
    sessions: state.sessions,
    totalRecordingMs: state.totalRecordingMs,
    totalWords: state.totalWords,
    totalRewriteMs: state.totalRewriteMs,
    totalTranscriptionMs: state.totalTranscriptionMs,
    averageSpeed: state.averageSpeed,
    estimatedTimeSaved: state.estimatedTimeSaved,
    efficiency: state.efficiency,
    resetStats: state.resetStats,
    initialize: state.initialize,
    reload: state.reload,
  }));

  useEffect(() => {
    initialize().catch(() => null);
  }, [initialize]);

  useEffect(() => {
    let unlistenHistory;
    let unlistenStats;

    const bind = async () => {
      unlistenHistory = await listen("history-updated", () => {
        reload().catch(() => null);
      });

      unlistenStats = await listen("stats-updated", () => {
        reload().catch(() => null);
      });
    };

    bind();

    return () => {
      unlistenHistory?.();
      unlistenStats?.();
    };
  }, [reload]);

  const cards = useMemo(
    () => [
      {
        label: t("stats.cards.sessions.label"),
        value: sessions,
        tone: "teal",
        note: t("stats.cards.sessions.note"),
      },
      {
        label: t("stats.cards.recording.label"),
        value: formatDuration(totalRecordingMs),
        tone: "default",
        note: t("stats.cards.recording.note"),
      },
      {
        label: t("stats.cards.transcribe.label"),
        value: formatDuration(totalTranscriptionMs),
        tone: "gold",
        note: t("stats.cards.transcribe.note"),
      },
      {
        label: t("stats.cards.rewrite.label"),
        value: formatDuration(totalRewriteMs),
        tone: "default",
        note: t("stats.cards.rewrite.note"),
      },
      {
        label: t("stats.cards.words.label"),
        value: totalWords.toLocaleString(),
        tone: "default",
        note: t("stats.cards.words.note"),
      },
      {
        label: t("stats.cards.speed.label"),
        value: `${averageSpeed()} wpm`,
        tone: "teal",
        note: t("stats.cards.speed.note"),
      },
      {
        label: t("stats.cards.saved.label"),
        value: formatDuration(estimatedTimeSaved()),
        tone: "gold",
        note: t("stats.cards.saved.note"),
      },
      {
        label: t("stats.cards.efficiency.label"),
        value: `${efficiency()}%`,
        tone: "teal",
        note: t("stats.cards.efficiency.note"),
      },
    ],
    [
      averageSpeed,
      efficiency,
      estimatedTimeSaved,
      sessions,
      t,
      totalRecordingMs,
      totalRewriteMs,
      totalTranscriptionMs,
      totalWords,
    ],
  );

  return (
    <div className="space-y-5">
      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
        {cards.map((card) => {
          const toneClass =
            card.tone === "gold"
              ? "from-vp-gold/20 to-transparent border-vp-gold/25"
              : card.tone === "teal"
                ? "from-vp-accent/20 to-transparent border-vp-accent/25"
                : "from-white/5 to-transparent border-vp-border/70";

          return (
            <div
              key={card.label}
              className={`rounded-[24px] border bg-[linear-gradient(180deg,rgba(7,17,19,0.72),rgba(14,26,29,0.92))] p-5 ${toneClass}`}
            >
              <p className="text-[10px] uppercase tracking-[0.24em] text-vp-muted">{card.label}</p>
              <p className="mt-4 font-mono text-3xl font-semibold tracking-tight text-vp-text">
                {card.value}
              </p>
              <p className="mt-2 text-sm text-vp-muted">{card.note}</p>
            </div>
          );
        })}
      </div>

      <div className="vp-card flex flex-wrap items-center justify-between gap-4 p-4">
        <p className="max-w-2xl text-sm leading-7 text-vp-muted">{t("stats.autoUpdate")}</p>
        <button
          type="button"
          onClick={() => {
            if (window.confirm(t("prompts.resetStats"))) {
              resetStats();
            }
          }}
          className="vp-btn-secondary"
        >
          {t("stats.reset")}
        </button>
      </div>
    </div>
  );
}

export default Stats;
