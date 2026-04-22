import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../i18n/useI18n";

function RewriteOverlay({
  rawText,
  rewrittenText,
  rewriteEnabled,
  onConfirm,
  onCancel,
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState(rewrittenText || rawText || "");
  const [showRaw, setShowRaw] = useState(false);
  const finalText = useMemo(() => draft.trim(), [draft]);

  useEffect(() => {
    setDraft(rewrittenText || rawText || "");
  }, [rawText, rewrittenText]);

  useEffect(() => {
    const handler = (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onCancel();
      }

      if (
        (event.key === "Enter" && !event.shiftKey) ||
        (event.key === "NumpadEnter" && !event.shiftKey)
      ) {
        if (document.activeElement?.tagName === "TEXTAREA") {
          event.preventDefault();
          onConfirm(finalText);
        }
      }
    };

    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [finalText, onCancel, onConfirm]);

  return (
    <div className="flex h-full flex-col gap-3 rounded-[28px] border border-vp-border/70 bg-vp-surface/90 p-4 text-vp-text shadow-panel backdrop-blur-xl">
      <div className="flex items-center justify-between">
        <div>
          <p className="text-xs uppercase tracking-[0.24em] text-vp-muted">
            {t("review.eyebrow")}
          </p>
          <h2 className="mt-1 text-base font-semibold">
            {rewriteEnabled ? t("review.cleaned") : t("review.raw")}
          </h2>
        </div>
        <button
          type="button"
          className="rounded-full border border-vp-border bg-white/5 px-3 py-1 text-xs text-vp-muted transition hover:border-vp-accent/50 hover:text-vp-text"
          onClick={() => setShowRaw((value) => !value)}
        >
          {showRaw ? t("review.hideRaw") : t("review.showRaw")}
        </button>
      </div>

      {showRaw && (
        <div className="rounded-2xl border border-vp-border/70 bg-vp-bg/65 px-3 py-2 text-sm text-vp-muted">
          {rawText || t("errors.noTranscriptionCaptured")}
        </div>
      )}

      <textarea
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        className="min-h-[124px] flex-1 resize-none rounded-2xl border border-vp-border bg-vp-bg/80 px-4 py-3 text-sm leading-6 text-vp-text outline-none ring-0 transition focus:border-vp-accent focus:shadow-[0_0_0_3px_rgba(108,92,231,0.18)]"
        placeholder={t("review.placeholder")}
      />

      <div className="flex items-center justify-between gap-3">
        <p className="text-xs text-vp-muted">{t("review.shortcuts")}</p>
        <div className="flex gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-2xl border border-vp-border bg-white/5 px-4 py-2 text-sm font-medium text-vp-text transition hover:border-vp-warning/50 hover:bg-vp-warning/10"
          >
            {t("common.cancel")}
          </button>
          <button
            type="button"
            onClick={() => onConfirm(finalText)}
            disabled={!finalText}
            className="rounded-2xl bg-vp-success px-4 py-2 text-sm font-semibold text-vp-bg transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {t("common.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}

export default RewriteOverlay;
