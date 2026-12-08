import i18next from "i18next";
import { initReactI18next } from "react-i18next";

import en from "../locales/en.json";
import frCa from "../locales/fr-CA.json";

export type AppLanguage = "fr-CA" | "en";

export const SUPPORTED_LANGUAGES: readonly AppLanguage[] = ["fr-CA", "en"];
export const supportedLanguages: readonly AppLanguage[] = SUPPORTED_LANGUAGES;

export const DEFAULT_LANGUAGE: AppLanguage = "fr-CA";
export const LANGUAGE_STORAGE_KEY = "paincave.language";

function readStoredLanguage(): AppLanguage | null {
  try {
    const stored = window.localStorage.getItem(LANGUAGE_STORAGE_KEY);
    return stored === "en" || stored === "fr-CA" ? stored : null;
  } catch {
    return null;
  }
}

export function normalizeLanguage(language: string | undefined): AppLanguage {
  if (language?.toLowerCase().startsWith("en")) {
    return "en";
  }
  return DEFAULT_LANGUAGE;
}

export function syncDocumentLanguage(language: string): AppLanguage {
  const normalized = normalizeLanguage(language);
  document.documentElement.lang = normalized;
  document.documentElement.dataset.language = normalized;
  return normalized;
}

export async function changeAppLanguage(language: AppLanguage): Promise<void> {
  try {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, language);
  } catch {
    // The in-memory i18n locale remains usable when storage is unavailable.
  }
  await i18next.changeLanguage(language);
  syncDocumentLanguage(language);
}

export const changeLanguage = changeAppLanguage;
export const syncHtmlLang = syncDocumentLanguage;

export async function initializeI18n(): Promise<void> {
  const initial = readStoredLanguage() ?? normalizeLanguage(i18next.language);
  await i18next.use(initReactI18next).init({
    resources: {
      "fr-CA": { translation: frCa },
      en: { translation: en },
    },
    lng: initial,
    fallbackLng: "fr-CA",
    supportedLngs: ["fr-CA", "en"],
    defaultNS: "translation",
    interpolation: { escapeValue: false },
  });
  syncDocumentLanguage(initial);
  i18next.on("languageChanged", (language) => {
    syncDocumentLanguage(language);
  });
}

void initializeI18n();

export { i18next };
export default i18next;
