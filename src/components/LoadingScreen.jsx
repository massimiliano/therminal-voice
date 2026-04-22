import logoMark from "../assets/logo-tv.png";
import { useI18n } from "../i18n/useI18n";

function LoadingScreen({ compact = false }) {
  const { t } = useI18n();

  return (
    <div
      className={`vp-shell flex h-full w-full items-center justify-center text-vp-text ${
        compact ? "px-3 py-2" : "px-8 py-8"
      }`}
    >
      <div
        className={`vp-panel flex items-center gap-4 ${
          compact ? "rounded-[24px] px-3 py-2" : "px-5 py-4"
        }`}
      >
        <div className="relative rounded-[22px] border border-vp-border/70 bg-vp-bg/80 p-2">
          <div className="absolute inset-0 rounded-[22px] bg-[radial-gradient(circle_at_top_left,rgba(98,216,200,0.18),transparent_50%),radial-gradient(circle_at_bottom_right,rgba(216,154,86,0.18),transparent_45%)]" />
          <img
            src={logoMark}
            alt={t("appName")}
            className={`${compact ? "h-7 w-7" : "h-10 w-10"} relative rounded-xl border border-vp-border bg-vp-surface/90 object-contain p-1`}
          />
        </div>
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="h-2 w-2 rounded-full bg-vp-accent animate-pulse" />
            <p className="text-[11px] uppercase tracking-[0.24em] text-vp-muted">{t("common.loading")}</p>
          </div>
          <p className={`mt-1 font-medium text-vp-text ${compact ? "text-[11px]" : "text-sm"}`}>
            {t("loadingScreen.title")}
          </p>
        </div>
      </div>
    </div>
  );
}

export default LoadingScreen;
