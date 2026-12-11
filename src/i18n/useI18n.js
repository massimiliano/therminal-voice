import { useMemo } from "react";
import { translations } from "./translations";
import { useSettingsStore } from "../stores/settingsStore";

function resolvePath(source, path) {
  return path.split(".").reduce((value, segment) => value?.[segment], source);
}

function interpolate(template, variables = {}) {
  return template.replace(/\{\{(\w+)\}\}/g, (_, key) => `${variables[key] ?? ""}`);
}

export function translate(language, key, variables) {
  const dictionary = translations[language] ?? translations.it;
  const fallback = translations.it;
  const raw = resolvePath(dictionary, key) ?? resolvePath(fallback, key) ?? key;

  // Una voce con due forme: "1 parola", "96 parole". La scelta la fa `count`.
  const chosen =
    raw && typeof raw === "object" && typeof variables?.count === "number"
      ? raw[variables.count === 1 ? "one" : "other"]
      : raw;

  if (typeof chosen !== "string") {
    return key;
  }

  return interpolate(chosen, variables);
}

export function useI18n() {
  const uiLanguage = useSettingsStore((state) => state.uiLanguage);

  return useMemo(
    () => ({
      uiLanguage,
      t: (key, variables) => translate(uiLanguage, key, variables),
    }),
    [uiLanguage],
  );
}
