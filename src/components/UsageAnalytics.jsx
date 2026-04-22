import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { listHistoryEntries } from "../lib/history";
import { useI18n } from "../i18n/useI18n";
import { useStatsStore } from "../stores/statsStore";

const CHART_COLORS = {
  recording: "#62d8c8",
  transcription: "#d89a56",
  rewrite: "#8bb8ff",
  sessions: "#62d8c8",
  words: "#d89a56",
};

function formatDuration(ms) {
  const totalSeconds = Math.max(0, Math.round(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes.toString().padStart(2, "0")}:${seconds.toString().padStart(2, "0")}`;
}

function formatPercent(value) {
  return `${Math.round(value)}%`;
}

function getStartOfDay(timestamp) {
  const date = new Date(timestamp);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

function formatDayLabel(timestamp, uiLanguage) {
  return new Intl.DateTimeFormat(uiLanguage === "en" ? "en-GB" : "it-IT", {
    weekday: "short",
  }).format(new Date(timestamp));
}

function buildLinePath(points, width, height, padding) {
  if (!points.length) {
    return "";
  }

  return points
    .map((point, index) => {
      const x = padding + (index * (width - padding * 2)) / Math.max(1, points.length - 1);
      const y = height - padding - point;
      return `${index === 0 ? "M" : "L"} ${x} ${y}`;
    })
    .join(" ");
}

function buildAreaPath(points, width, height, padding) {
  if (!points.length) {
    return "";
  }

  const line = buildLinePath(points, width, height, padding);
  const startX = padding;
  const endX = padding + ((width - padding * 2) * (points.length - 1)) / Math.max(1, points.length - 1);
  return `${line} L ${endX} ${height - padding} L ${startX} ${height - padding} Z`;
}

function ChartShell({ title, subtitle, children, footer }) {
  return (
    <div className="vp-card flex h-full flex-col p-5">
      <div className="mb-4">
        <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">{title}</p>
        {subtitle ? <p className="mt-2 text-sm leading-6 text-vp-muted">{subtitle}</p> : null}
      </div>
      <div className="flex-1">{children}</div>
      {footer ? <div className="mt-4">{footer}</div> : null}
    </div>
  );
}

function DonutChart({ segments, total, centerLabel, centerValue }) {
  const radius = 54;
  const circumference = 2 * Math.PI * radius;
  let offset = 0;

  return (
    <div className="flex flex-col gap-5 lg:flex-row lg:items-center">
      <div className="relative mx-auto h-[148px] w-[148px] shrink-0">
        <svg viewBox="0 0 140 140" className="h-full w-full -rotate-90">
          <circle
            cx="70"
            cy="70"
            r={radius}
            fill="none"
            stroke="rgba(255,255,255,0.08)"
            strokeWidth="14"
          />
          {segments.map((segment) => {
            const length = total > 0 ? (segment.value / total) * circumference : 0;
            const node = (
              <circle
                key={segment.label}
                cx="70"
                cy="70"
                r={radius}
                fill="none"
                stroke={segment.color}
                strokeWidth="14"
                strokeLinecap="round"
                strokeDasharray={`${Math.max(length, 0)} ${circumference}`}
                strokeDashoffset={-offset}
              />
            );
            offset += length;
            return node;
          })}
        </svg>
        <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
          <p className="text-[10px] uppercase tracking-[0.24em] text-vp-muted">{centerLabel}</p>
          <p className="mt-2 font-mono text-2xl font-semibold text-vp-text">{centerValue}</p>
        </div>
      </div>

      <div className="grid flex-1 gap-3">
        {segments.map((segment) => (
          <div
            key={segment.label}
            className="rounded-[18px] border border-vp-border/70 bg-vp-bg/45 px-4 py-3"
          >
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-3">
                <span
                  className="h-3 w-3 rounded-full"
                  style={{ backgroundColor: segment.color }}
                  aria-hidden="true"
                />
                <span className="text-sm text-vp-text">{segment.label}</span>
              </div>
              <span className="font-mono text-sm text-vp-text">{segment.displayValue}</span>
            </div>
            <div className="mt-2 h-2 rounded-full bg-white/5">
              <div
                className="h-2 rounded-full"
                style={{
                  width: `${total > 0 ? (segment.value / total) * 100 : 0}%`,
                  backgroundColor: segment.color,
                }}
              />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function TrendChart({ series, uiLanguage, accentColor }) {
  const width = 520;
  const height = 220;
  const padding = 24;
  const maxValue = Math.max(...series.map((item) => item.value), 1);
  const normalizedPoints = series.map((item) => ((item.value / maxValue) * (height - padding * 2)));
  const linePath = buildLinePath(normalizedPoints, width, height, padding);
  const areaPath = buildAreaPath(normalizedPoints, width, height, padding);

  return (
    <div className="space-y-4">
      <div className="rounded-[22px] border border-vp-border/70 bg-vp-bg/45 p-3">
        <svg viewBox={`0 0 ${width} ${height}`} className="h-[220px] w-full" aria-hidden="true">
          {[0.25, 0.5, 0.75].map((step) => {
            const y = padding + (height - padding * 2) * step;
            return (
              <line
                key={step}
                x1={padding}
                x2={width - padding}
                y1={y}
                y2={y}
                stroke="rgba(255,255,255,0.08)"
                strokeWidth="1"
              />
            );
          })}
          <path d={areaPath} fill={`${accentColor}22`} />
          <path
            d={linePath}
            fill="none"
            stroke={accentColor}
            strokeWidth="3"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          {series.map((item, index) => {
            const x = padding + (index * (width - padding * 2)) / Math.max(1, series.length - 1);
            const y = height - padding - normalizedPoints[index];
            return (
              <circle key={item.key} cx={x} cy={y} r="4" fill={accentColor} />
            );
          })}
        </svg>
      </div>
      <div className="grid grid-cols-7 gap-2 text-center text-[11px] uppercase tracking-[0.18em] text-vp-muted">
        {series.map((item) => (
          <div key={item.key} className="rounded-[14px] border border-vp-border/50 bg-vp-bg/35 px-2 py-2">
            <p>{item.label}</p>
            <p className="mt-2 font-mono text-sm text-vp-text">
              {item.value.toLocaleString(uiLanguage === "en" ? "en-GB" : "it-IT")}
            </p>
          </div>
        ))}
      </div>
    </div>
  );
}

function SpeedBars({ series, uiLanguage }) {
  const width = 520;
  const height = 220;
  const padding = 24;
  const maxValue = Math.max(...series.map((item) => item.value), 1);
  const barWidth = (width - padding * 2) / Math.max(series.length, 1) - 10;

  return (
    <div className="space-y-4">
      <div className="rounded-[22px] border border-vp-border/70 bg-vp-bg/45 p-3">
        <svg viewBox={`0 0 ${width} ${height}`} className="h-[220px] w-full" aria-hidden="true">
          <line
            x1={padding}
            x2={width - padding}
            y1={height - padding}
            y2={height - padding}
            stroke="rgba(255,255,255,0.12)"
            strokeWidth="1"
          />
          {series.map((item, index) => {
            const x = padding + index * (barWidth + 10);
            const barHeight = maxValue > 0 ? (item.value / maxValue) * (height - padding * 2) : 0;
            return (
              <g key={item.key}>
                <rect
                  x={x}
                  y={height - padding - barHeight}
                  width={barWidth}
                  height={barHeight}
                  rx="10"
                  fill={CHART_COLORS.rewrite}
                  opacity="0.9"
                />
              </g>
            );
          })}
        </svg>
      </div>
      <div className="grid grid-cols-7 gap-2 text-center text-[11px] uppercase tracking-[0.18em] text-vp-muted">
        {series.map((item) => (
          <div key={item.key} className="rounded-[14px] border border-vp-border/50 bg-vp-bg/35 px-2 py-2">
            <p>{item.label}</p>
            <p className="mt-2 font-mono text-sm text-vp-text">
              {item.value.toLocaleString(uiLanguage === "en" ? "en-GB" : "it-IT")}
            </p>
          </div>
        ))}
      </div>
    </div>
  );
}

function UtilizationBars({ items, total, valueLabel }) {
  return (
    <div className="space-y-3">
      {items.map((item) => (
        <div
          key={item.label}
          className="rounded-[18px] border border-vp-border/70 bg-vp-bg/45 px-4 py-3"
        >
          <div className="flex items-center justify-between gap-3">
            <span className="text-sm text-vp-text">{item.label}</span>
            <span className="font-mono text-sm text-vp-text">
              {item.value} {valueLabel}
            </span>
          </div>
          <div className="mt-3 h-2 rounded-full bg-white/5">
            <div
              className="h-2 rounded-full bg-[linear-gradient(90deg,rgba(98,216,200,0.92),rgba(216,154,86,0.92))]"
              style={{ width: `${total > 0 ? (item.value / total) * 100 : 0}%` }}
            />
          </div>
        </div>
      ))}
    </div>
  );
}

function UsageAnalytics() {
  const { t, uiLanguage } = useI18n();
  const [entries, setEntries] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const { resetAt, initialize, reload } = useStatsStore((state) => ({
    resetAt: state.resetAt,
    initialize: state.initialize,
    reload: state.reload,
  }));

  const loadAnalytics = useCallback(async () => {
    try {
      setLoading(true);
      setError("");
      await initialize();
      await reload();
      const nextEntries = await listHistoryEntries();
      setEntries(nextEntries);
    } catch (nextError) {
      setError(nextError.message || t("analytics.error"));
    } finally {
      setLoading(false);
    }
  }, [initialize, reload, t]);

  useEffect(() => {
    loadAnalytics();
  }, [loadAnalytics]);

  useEffect(() => {
    let unlistenHistory;
    let unlistenStats;

    const bind = async () => {
      unlistenHistory = await listen("history-updated", loadAnalytics);
      unlistenStats = await listen("stats-updated", loadAnalytics);
    };

    bind();

    return () => {
      unlistenHistory?.();
      unlistenStats?.();
    };
  }, [loadAnalytics]);

  const activeEntries = useMemo(
    () =>
      [...entries]
        .filter((entry) => entry.createdAt > (resetAt || 0))
        .sort((left, right) => left.createdAt - right.createdAt),
    [entries, resetAt],
  );

  const analytics = useMemo(() => {
    if (!activeEntries.length) {
      return null;
    }

    const totals = activeEntries.reduce(
      (accumulator, entry) => ({
        recordingMs: accumulator.recordingMs + entry.recordingMs,
        transcriptionMs: accumulator.transcriptionMs + entry.transcriptionMs,
        rewriteMs: accumulator.rewriteMs + entry.rewriteMs,
        words: accumulator.words + entry.wordCount,
      }),
      {
        recordingMs: 0,
        transcriptionMs: 0,
        rewriteMs: 0,
        words: 0,
      },
    );

    const totalActiveTime =
      totals.recordingMs + totals.transcriptionMs + totals.rewriteMs;
    const timeBreakdown = [
      {
        key: "recording",
        label: t("analytics.breakdown.recording"),
        value: totals.recordingMs,
        color: CHART_COLORS.recording,
        displayValue: formatDuration(totals.recordingMs),
      },
      {
        key: "transcription",
        label: t("analytics.breakdown.transcription"),
        value: totals.transcriptionMs,
        color: CHART_COLORS.transcription,
        displayValue: formatDuration(totals.transcriptionMs),
      },
      {
        key: "rewrite",
        label: t("analytics.breakdown.rewrite"),
        value: totals.rewriteMs,
        color: CHART_COLORS.rewrite,
        displayValue: formatDuration(totals.rewriteMs),
      },
    ];

    const todayStart = getStartOfDay(Date.now());
    const dailySeries = Array.from({ length: 7 }, (_, index) => {
      const dayStart = todayStart - (6 - index) * 24 * 60 * 60 * 1000;
      const dayEnd = dayStart + 24 * 60 * 60 * 1000;
      const entriesForDay = activeEntries.filter(
        (entry) => entry.createdAt >= dayStart && entry.createdAt < dayEnd,
      );

      return {
        key: String(dayStart),
        label: formatDayLabel(dayStart, uiLanguage),
        value: entriesForDay.reduce((sum, entry) => sum + entry.wordCount, 0),
        sessions: entriesForDay.length,
      };
    });

    const lastSevenSessions = activeEntries.slice(-7).map((entry, index) => ({
      key: String(entry.id),
      label: String(index + 1),
      value:
        entry.recordingMs > 0
          ? Math.round((entry.wordCount / entry.recordingMs) * 60000)
          : 0,
    }));

    const dayParts = [
      { label: t("analytics.dayParts.night"), from: 0, to: 6 },
      { label: t("analytics.dayParts.morning"), from: 6, to: 12 },
      { label: t("analytics.dayParts.afternoon"), from: 12, to: 18 },
      { label: t("analytics.dayParts.evening"), from: 18, to: 24 },
    ].map((part) => ({
      ...part,
      value: activeEntries.filter((entry) => {
        const hour = new Date(entry.createdAt).getHours();
        return hour >= part.from && hour < part.to;
      }).length,
    }));

    const lastWeekWords = dailySeries.slice(-7).reduce((sum, day) => sum + day.value, 0);
    const previousWeekWords = activeEntries
      .filter((entry) => entry.createdAt >= todayStart - 14 * 24 * 60 * 60 * 1000 && entry.createdAt < todayStart - 7 * 24 * 60 * 60 * 1000)
      .reduce((sum, entry) => sum + entry.wordCount, 0);
    const wordTrend =
      previousWeekWords > 0
        ? ((lastWeekWords - previousWeekWords) / previousWeekWords) * 100
        : lastWeekWords > 0
          ? 100
          : 0;

    const bestSpeed = lastSevenSessions.reduce(
      (max, session) => Math.max(max, session.value),
      0,
    );
    const averageSessionTime = Math.round(totalActiveTime / activeEntries.length);
    const busiestDay = [...dailySeries].sort((left, right) => right.sessions - left.sessions)[0];

    return {
      totalActiveTime,
      timeBreakdown,
      dailySeries,
      lastSevenSessions,
      dayParts,
      summaries: [
        {
          label: t("analytics.summary.sessionsLast7Days"),
          value: dailySeries.reduce((sum, day) => sum + day.sessions, 0),
          note: t("analytics.summary.sessionsLast7DaysNote"),
        },
        {
          label: t("analytics.summary.wordsTrend"),
          value: `${wordTrend >= 0 ? "+" : ""}${formatPercent(wordTrend)}`,
          note: t("analytics.summary.wordsTrendNote"),
        },
        {
          label: t("analytics.summary.bestSpeed"),
          value: `${bestSpeed} wpm`,
          note: t("analytics.summary.bestSpeedNote"),
        },
        {
          label: t("analytics.summary.averageSession"),
          value: formatDuration(averageSessionTime),
          note:
            busiestDay?.sessions > 0
              ? t("analytics.summary.averageSessionNote", { day: busiestDay.label })
              : t("analytics.summary.averageSessionFallback"),
        },
      ],
    };
  }, [activeEntries, resetAt, t, uiLanguage]);

  if (loading) {
    return <div className="vp-card px-4 py-6 text-sm text-vp-muted">{t("analytics.loading")}</div>;
  }

  if (error) {
    return (
      <div className="rounded-[24px] border border-vp-warning/40 bg-vp-warning/10 px-4 py-6 text-sm text-vp-warning">
        {error}
      </div>
    );
  }

  if (!analytics) {
    return (
      <div className="vp-card px-5 py-6">
        <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
          {t("analytics.emptyEyebrow")}
        </p>
        <p className="mt-3 text-lg font-semibold text-vp-text">{t("analytics.emptyTitle")}</p>
        <p className="mt-3 max-w-3xl text-sm leading-7 text-vp-muted">
          {t("analytics.emptyDescription")}
        </p>
      </div>
    );
  }

  return (
    <div className="space-y-5">
      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
        {analytics.summaries.map((item) => (
          <div
            key={item.label}
            className="rounded-[24px] border border-vp-border/70 bg-[linear-gradient(180deg,rgba(7,17,19,0.74),rgba(14,26,29,0.92))] p-5"
          >
            <p className="text-[10px] uppercase tracking-[0.24em] text-vp-muted">{item.label}</p>
            <p className="mt-4 font-mono text-3xl font-semibold tracking-tight text-vp-text">
              {item.value}
            </p>
            <p className="mt-2 text-sm text-vp-muted">{item.note}</p>
          </div>
        ))}
      </div>

      <div className="grid gap-4 xl:grid-cols-12">
        <div className="xl:col-span-5">
          <ChartShell
            title={t("analytics.charts.timeBreakdownTitle")}
            subtitle={t("analytics.charts.timeBreakdownDescription")}
          >
            <DonutChart
              segments={analytics.timeBreakdown}
              total={analytics.totalActiveTime}
              centerLabel={t("analytics.charts.timeBreakdownCenter")}
              centerValue={formatDuration(analytics.totalActiveTime)}
            />
          </ChartShell>
        </div>

        <div className="xl:col-span-7">
          <ChartShell
            title={t("analytics.charts.outputTrendTitle")}
            subtitle={t("analytics.charts.outputTrendDescription")}
            footer={
              <div className="flex flex-wrap gap-2">
                {analytics.dailySeries.map((day) => (
                  <span key={day.key} className="vp-pill">
                    {day.label}: {day.sessions} {t("analytics.sessionsShort")}
                  </span>
                ))}
              </div>
            }
          >
            <TrendChart
              series={analytics.dailySeries}
              uiLanguage={uiLanguage}
              accentColor={CHART_COLORS.words}
            />
          </ChartShell>
        </div>

        <div className="xl:col-span-6">
          <ChartShell
            title={t("analytics.charts.speedTitle")}
            subtitle={t("analytics.charts.speedDescription")}
          >
            <SpeedBars series={analytics.lastSevenSessions} uiLanguage={uiLanguage} />
          </ChartShell>
        </div>

        <div className="xl:col-span-6">
          <ChartShell
            title={t("analytics.charts.utilizationTitle")}
            subtitle={t("analytics.charts.utilizationDescription")}
          >
            <UtilizationBars
              items={analytics.dayParts}
              total={analytics.dayParts.reduce((sum, item) => sum + item.value, 0)}
              valueLabel={t("analytics.sessionsShort")}
            />
          </ChartShell>
        </div>
      </div>
    </div>
  );
}

export default UsageAnalytics;
