import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Sidebar, type Section } from "@/components/Sidebar";
import { TranscriptPage } from "@/features/transcript/TranscriptPage";
import { DownloadPage } from "@/features/download/DownloadPage";
import { SettingsPage } from "@/features/settings/SettingsPage";

export default function App() {
  const [section, setSection] = useState<Section>("transcript");
  const { t } = useTranslation();

  return (
    <div className="flex h-full bg-neutral-50 text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100">
      <Sidebar current={section} onSelect={setSection} />
      <main className="flex-1 overflow-y-auto p-8" aria-label={t(`nav.${section}`)}>
        {section === "transcript" && <TranscriptPage />}
        {section === "download" && <DownloadPage />}
        {section === "settings" && <SettingsPage />}
      </main>
    </div>
  );
}
