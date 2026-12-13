import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sidebar, type Section } from "@/components/Sidebar";
import { ErrorBox } from "@/components/ErrorBox";
import { TranscriptPage } from "@/features/transcript/TranscriptPage";
import { DownloadPage } from "@/features/download/DownloadPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { SetupScreen } from "@/features/setup/SetupScreen";
import { api, toAppError, toolsToInstall, type AppError, type ToolStatus } from "@/lib/api";

type Boot = { phase: "checking" } | { phase: "setup"; statuses: ToolStatus[] } | { phase: "ready" } | { phase: "error"; error: AppError };

export default function App() {
  const [boot, setBoot] = useState<Boot>({ phase: "checking" });
  const [section, setSection] = useState<Section>("transcript");
  const { t } = useTranslation();

  useEffect(() => {
    let cancelled = false;
    api
      .getToolStatuses()
      .then((statuses) => {
        if (cancelled) return;
        setBoot(toolsToInstall(statuses).length > 0 ? { phase: "setup", statuses } : { phase: "ready" });
      })
      .catch((e) => !cancelled && setBoot({ phase: "error", error: toAppError(e) }));
    return () => {
      cancelled = true;
    };
  }, []);

  if (boot.phase === "checking") {
    return (
      <p role="status" data-testid="boot-checking" className="flex h-full items-center justify-center text-sm text-neutral-500">
        {t("setup.checking")}
      </p>
    );
  }
  if (boot.phase === "error") {
    return (
      <div className="p-8">
        <ErrorBox error={boot.error} />
      </div>
    );
  }
  if (boot.phase === "setup") {
    return <SetupScreen initial={boot.statuses} onDone={() => setBoot({ phase: "ready" })} />;
  }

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
