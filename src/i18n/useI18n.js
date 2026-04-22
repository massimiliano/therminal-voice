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

  if (typeof raw !== "string") {
    return key;
  }

  return interpolate(raw, variables);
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
