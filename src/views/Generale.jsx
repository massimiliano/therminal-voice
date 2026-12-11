import { useCallback, useEffect, useState } from "react";
import {
  disable as disableAutostart,
  enable as enableAutostart,
  isEnabled as isAutostartEnabled,
} from "@tauri-apps/plugin-autostart";
import { IconExternal } from "../components/icons";
import { Group, Row, Switch } from "../components/ui";
import { useI18n } from "../i18n/useI18n";
import {
  currentMicrophone,
  openPrivacySettings,
  requestAccessibility,
  requestInputMonitoring,
  retryGesture,
} from "../lib/app";
import { UI_LANGUAGES } from "../lib/constants";
import { logDebug } from "../lib/debugLog";
import { useSettingsStore } from "../stores/settingsStore";

/// I tre permessi, nell'ordine in cui servono: vedere fn, incollare, sentire.
const PERMISSIONS = [
  { name: "inputMonitoring", request: requestInputMonitoring },
  { name: "accessibility", request: requestAccessibility },
  { name: "microphone", request: null },
];

function Generale({ readiness }) {
  const { t } = useI18n();
  const settings = useSettingsStore((state) => state);
  const permissions = readiness.permissions;

  const [microphone, setMicrophone] = useState(null);
  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(true);
  const [autostartError, setAutostartError] = useState("");

  useEffect(() => {
    let active = true;

    currentMicrophone()
      .then((name) => active && setMicrophone(name || ""))
      .catch(() => active && setMicrophone(""));

    isAutostartEnabled()
      .then((enabled) => active && setAutostart(Boolean(enabled)))
      .catch((error) => active && setAutostartError(error?.message || String(error)))
      .finally(() => active && setAutostartBusy(false));

    return () => {
      active = false;
    };
  }, []);

  const toggleAutostart = useCallback(
    async (next) => {
      setAutostartBusy(true);
      setAutostartError("");

      try {
        if (next) {
          await enableAutostart();
        } else {
          await disableAutostart();
        }
        setAutostart(next);
      } catch (error) {
        setAutostartError(error?.message || String(error));
      } finally {
        setAutostartBusy(false);
      }
    },
    [],
  );

  const grant = async (permission) => {
    try {
      // La richiesta fa comparire il dialogo di sistema la prima volta; dopo un
      // rifiuto non compare piu, e l'unica strada sono le Impostazioni.
      await permission.request?.();
      await openPrivacySettings(permission.name);
    } catch (error) {
      logDebug(`Richiesta del permesso ${permission.name} fallita: ${error?.message || String(error)}`);
    }
  };

  const firstMissing = PERMISSIONS.find(
    (permission) => permissions && permissions[permission.name] !== "granted",
  )?.name;
  const listenerReady = permissions?.keyListenerRunning && permissions?.keyListenerReceiving;
  const canStartListener =
    permissions?.accessibility === "granted" &&
    permissions?.inputMonitoring === "granted" &&
    !permissions?.keyListenerRunning;

  return (
    <>
      <header className="tv-view-head">
        <h1 className="tv-title">{t("nav.general")}</h1>
      </header>

      <div className="tv-scroll">
        <Group title={t("general.permissions")} note={t("general.permissionsNote")}>
          {PERMISSIONS.map((permission) => {
            const state = permissions?.[permission.name];
            const granted = state === "granted";
            // Una sola azione principale per volta: il primo permesso che manca,
            // nell'ordine in cui vanno concessi.
            const next = firstMissing === permission.name;

            return (
              <Row
                key={permission.name}
                label={t(`general.permission.${permission.name}`)}
                hint={t(`general.permissionWhy.${permission.name}`)}
              >
                <div className="tv-inline">
                  <span className="tv-status-word" data-ok={granted ? "true" : "false"}>
                    {state ? t(`general.permissionState.${state}`) : t("common.loading")}
                  </span>
                  {state && !granted ? (
                    <button
                      type="button"
                      className="tv-btn"
                      data-kind={next ? "primary" : undefined}
                      onClick={() => grant(permission)}
                    >
                      {t("general.openSystemSettings")}
                      <IconExternal size={14} />
                    </button>
                  ) : null}
                </div>
              </Row>
            );
          })}

          <Row label={t("general.gesture")} hint={t("general.gestureWhy")}>
            <div className="tv-inline">
              <span className="tv-status-word" data-ok={listenerReady ? "true" : "false"}>
                {!permissions
                  ? t("common.loading")
                  : listenerReady
                    ? t("general.gestureReady")
                    : permissions.keyListenerRunning
                      ? t("general.gestureWaiting")
                      : t("general.gestureStopped")}
              </span>
              {canStartListener ? (
                <button type="button" className="tv-btn" data-kind="primary" onClick={() => retryGesture()}>
                  {t("general.gestureStart")}
                </button>
              ) : null}
            </div>
          </Row>
        </Group>

        <Group title={t("general.dictating")}>
          <Row label={t("general.howDictate")}>
            <div className="tv-inline">
              <kbd className="tv-kbd">fn</kbd>
              <span>{t("general.howDictateBody")}</span>
            </div>
          </Row>
          <Row label={t("general.howRecover")}>
            <div className="tv-inline">
              <span>
                <kbd className="tv-kbd">⌃</kbd> <kbd className="tv-kbd">⌘</kbd> <kbd className="tv-kbd">V</kbd>
              </span>
            </div>
            <p className="tv-note">{t("general.howRecoverBody")}</p>
          </Row>
          <Row label={t("general.howCancel")}>
            <p className="tv-note" style={{ marginTop: "0.3125rem" }}>
              {t("general.howCancelBody")}
            </p>
          </Row>
          <Row label={t("general.microphone")} hint={t("general.microphoneHint")}>
            <p className="tv-note" style={{ marginTop: "0.3125rem" }}>
              {microphone === null
                ? t("common.loading")
                : microphone || t("general.microphoneNone")}
            </p>
          </Row>
        </Group>

        <Group title={t("general.pill")}>
          <Row label={t("general.liveText")} hint={t("general.liveTextHint")}>
            <Switch
              checked={settings.liveText}
              onChange={settings.setLiveText}
              label={t("general.liveText")}
            />
          </Row>
          <Row label={t("general.pillMove")}>
            <p className="tv-note" style={{ marginTop: "0.3125rem" }}>
              {t("general.pillMoveBody")}
            </p>
          </Row>
          <Row label={t("general.pillClick")}>
            <p className="tv-note" style={{ marginTop: "0.3125rem" }}>
              {t("general.pillClickBody")}
            </p>
          </Row>
          <Row label={t("general.pillVisible")}>
            <p className="tv-note" style={{ marginTop: "0.3125rem" }}>
              {t("general.pillVisibleBody")}
            </p>
          </Row>
        </Group>

        <Group title={t("general.app")}>
          <Row label={t("general.autostart")} hint={t("general.autostartHint")}>
            <Switch
              checked={autostart}
              onChange={toggleAutostart}
              disabled={autostartBusy}
              label={t("general.autostart")}
            />
            {autostartError ? (
              <p className="tv-note" data-tone="error" role="alert">
                {autostartError}
              </p>
            ) : null}
          </Row>
          <Row label={t("general.uiLanguage")} htmlFor="tv-ui-language">
            <select
              id="tv-ui-language"
              className="tv-select"
              value={settings.uiLanguage}
              onChange={(event) => settings.setUiLanguage(event.target.value)}
            >
              {UI_LANGUAGES.map((language) => (
                <option key={language.code} value={language.code}>
                  {t(`languages.ui.${language.code}`)}
                </option>
              ))}
            </select>
          </Row>
        </Group>
      </div>
    </>
  );
}

export default Generale;
