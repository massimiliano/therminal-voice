import { Group, Row, SecretField } from "../components/ui";
import { useI18n } from "../i18n/useI18n";
import { ENGINES, TRANSCRIPTION_LANGUAGES, WHISPER_MODELS } from "../lib/constants";
import { testGroqConnection } from "../lib/groq";
import { testScribeConnection } from "../lib/scribe";
import { useSettingsStore } from "../stores/settingsStore";

function Motore({ readiness }) {
  const { t } = useI18n();
  const settings = useSettingsStore((state) => state);
  const engine = readiness.engine;

  const secretLabels = (okKey) => ({
    show: t("common.show"),
    hide: t("common.hide"),
    test: t("engine.test"),
    testing: t("engine.testing"),
    empty: t("engine.enterKeyFirst"),
    failed: t("engine.testFailed"),
    ok: t(okKey),
  });

  return (
    <>
      <header className="tv-view-head">
        <div>
          <h1 className="tv-title">{t("nav.engine")}</h1>
          <p className="tv-lede">{t("engine.lede")}</p>
        </div>
      </header>

      <div className="tv-scroll">
        <Group>
          <Row
            label={t("engine.engine")}
            hint={t(`engine.engineHint.${engine}`)}
            htmlFor="tv-engine"
          >
            <select
              id="tv-engine"
              className="tv-select"
              value={engine}
              onChange={(event) => settings.setEngine(event.target.value)}
            >
              {ENGINES.map((item) => (
                <option key={item.id} value={item.id}>
                  {t(`engine.engines.${item.id}`)}
                </option>
              ))}
            </select>
          </Row>

          <Row
            label={t("engine.elevenKey")}
            hint={engine === "elevenlabs" ? t("engine.keyStays") : t("engine.elevenKeyUnused")}
            htmlFor="tv-eleven-key"
          >
            <SecretField
              id="tv-eleven-key"
              value={settings.elevenLabsApiKey}
              onChange={settings.setElevenLabsApiKey}
              placeholder="sk_…"
              labels={secretLabels("engine.elevenOk")}
              onTest={testScribeConnection}
            />
          </Row>

          <Row
            label={t("engine.groqKey")}
            hint={engine === "elevenlabs" ? t("engine.groqReserve") : t("engine.keyStays")}
            htmlFor="tv-groq-key"
          >
            <SecretField
              id="tv-groq-key"
              value={settings.apiKey}
              onChange={settings.setApiKey}
              placeholder="gsk_…"
              labels={secretLabels("engine.groqOk")}
              onTest={testGroqConnection}
            />
          </Row>
        </Group>

        <Group title={t("engine.speech")}>
          <Row label={t("engine.language")} hint={t("engine.languageHint")} htmlFor="tv-language">
            <select
              id="tv-language"
              className="tv-select"
              value={settings.language}
              onChange={(event) => settings.setLanguage(event.target.value)}
            >
              {TRANSCRIPTION_LANGUAGES.map((language) => (
                <option key={language.code} value={language.code}>
                  {t(`languages.transcription.${language.code}`)}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("engine.whisperModel")} hint={t("engine.whisperHint")} htmlFor="tv-whisper">
            <select
              id="tv-whisper"
              className="tv-select"
              value={settings.whisperModel}
              onChange={(event) => settings.setWhisperModel(event.target.value)}
            >
              {WHISPER_MODELS.map((model) => (
                <option key={model.id} value={model.id}>
                  {t(`engine.whisper.${model.id}`)}
                </option>
              ))}
            </select>
          </Row>
        </Group>

        <Group title={t("engine.chainTitle")} note={t(`engine.chainNote.${engine}`)}>
          <ol className="tv-steps" style={{ maxWidth: "40rem" }}>
            {(engine === "elevenlabs"
              ? ["chainLive", "chainWhole", "chainGroq", "chainKept"]
              : ["chainGroqOnly", "chainKept"]
            ).map((key) => (
              <li key={key}>
                <span>{t(`engine.${key}`)}</span>
              </li>
            ))}
          </ol>
        </Group>
      </div>
    </>
  );
}

export default Motore;
