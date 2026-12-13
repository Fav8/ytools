import i18n from "i18next";
import LanguageDetector from "i18next-browser-languagedetector";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import it from "./locales/it.json";

export const SUPPORTED_LANGUAGES = ["it", "en"] as const;
export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number];

/** Key under which the user's explicit language choice is stored. Absent = follow the system. */
export const LANGUAGE_STORAGE_KEY = "ytools.language";

export const resources = {
  it: { translation: it },
  en: { translation: en },
} as const;

void i18n
  .use(LanguageDetector)
  .use(initReactI18next)
  .init({
    resources,
    fallbackLng: "en",
    supportedLngs: SUPPORTED_LANGUAGES,
    nonExplicitSupportedLngs: true,
    interpolation: { escapeValue: false },
    detection: {
      order: ["localStorage", "navigator"],
      lookupLocalStorage: LANGUAGE_STORAGE_KEY,
      caches: [],
    },
  });

/** Sets the UI language. `null` means "follow the system language". */
export function setUiLanguage(lang: SupportedLanguage | null) {
  if (lang === null) {
    localStorage.removeItem(LANGUAGE_STORAGE_KEY);
    const detected = navigator.language.split("-")[0];
    void i18n.changeLanguage(
      (SUPPORTED_LANGUAGES as readonly string[]).includes(detected) ? detected : "en",
    );
  } else {
    localStorage.setItem(LANGUAGE_STORAGE_KEY, lang);
    void i18n.changeLanguage(lang);
  }
}

export default i18n;
