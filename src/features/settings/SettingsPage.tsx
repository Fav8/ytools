import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";
import { ToolsSection } from "./ToolsSection";
import { UpdateSection } from "./UpdateSection";
import { WhisperSection } from "./WhisperSection";
import type { AppUpdater } from "@/features/update/useAppUpdate";
import { LANGUAGE_STORAGE_KEY, setUiLanguage, type SupportedLanguage } from "@/i18n";

const LANGUAGE_LABELS: Record<SupportedLanguage, string> = {
  it: "Italiano",
  en: "English",
};

export function SettingsPage({ updater }: { updater: AppUpdater }) {
  const { t } = useTranslation();
  const stored = localStorage.getItem(LANGUAGE_STORAGE_KEY) ?? "system";

  return (
    <section data-testid="page-settings" className="mx-auto flex max-w-3xl flex-col gap-8">
      <PageHeader title={t("settings.title")} />
      <label className="flex max-w-sm flex-col gap-2 text-sm">
        <span className="font-medium">{t("settings.language")}</span>
        <select
          data-testid="language-select"
          defaultValue={stored}
          onChange={(e) => {
            const v = e.target.value;
            setUiLanguage(v === "system" ? null : (v as SupportedLanguage));
          }}
          className="rounded-md border border-neutral-300 bg-white px-3 py-2 dark:border-neutral-700 dark:bg-neutral-900"
        >
          <option value="system">{t("settings.languageSystem")}</option>
          {(Object.keys(LANGUAGE_LABELS) as SupportedLanguage[]).map((lang) => (
            <option key={lang} value={lang}>
              {LANGUAGE_LABELS[lang]}
            </option>
          ))}
        </select>
      </label>
      <WhisperSection />
      <ToolsSection />
      <UpdateSection updater={updater} />
    </section>
  );
}
