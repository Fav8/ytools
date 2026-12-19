import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask } from "@tauri-apps/plugin-dialog";
import { Sidebar, type Section } from "@/components/Sidebar";
import { ErrorBox } from "@/components/ErrorBox";
import { TranscriptPage } from "@/features/transcript/TranscriptPage";
import { DownloadPage } from "@/features/download/DownloadPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { SetupScreen } from "@/features/setup/SetupScreen";
import { UpdateBanner } from "@/features/update/UpdateBanner";
import { useAppUpdate } from "@/features/update/useAppUpdate";
import { useWhisperJob } from "@/features/transcript/useWhisperJob";
import { useDownloadJob } from "@/features/download/useDownloadJob";
import { api, toAppError, toolsToInstall, type AppError, type ToolStatus } from "@/lib/api";

/** Removes a Tauri listener, ignoring failures (sync or async): the window may already be gone. */
function safeUnlisten(fn: (() => void) | undefined) {
  try {
    const r = fn?.() as unknown;
    if (r instanceof Promise) r.catch(() => {});
  } catch {
    // ignore
  }
}

type Boot =
  | { phase: "checking" }
  | { phase: "setup"; statuses: ToolStatus[] }
  | { phase: "ready" }
  | { phase: "error"; error: AppError };

export default function App() {
  const updater = useAppUpdate();
  const [boot, setBoot] = useState<Boot>({ phase: "checking" });
  const [section, setSection] = useState<Section>("transcript");
  const { t } = useTranslation();
  // Owned here so running jobs go on while the user browses other sections.
  const whisper = useWhisperJob();
  const download = useDownloadJob();
  const { runningRef: whisperRunning } = whisper;
  const { runningRef: downloadRunning } = download;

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

  // Closing the window while something is running asks for confirmation.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    try {
      getCurrentWindow()
        .onCloseRequested(async (event) => {
          if (!whisperRunning.current && !downloadRunning.current) return;
          const message =
            whisperRunning.current && downloadRunning.current
              ? t("close.confirmBoth")
              : whisperRunning.current
                ? t("close.confirm")
                : t("close.confirmDownload");
          const quit = await ask(message, {
            title: t("close.title"),
            kind: "warning",
            okLabel: t("close.quit"),
            cancelLabel: t("close.stay"),
          });
          if (!quit) event.preventDefault();
        })
        .then(
          (fn) => {
            // Unmounted before the listener was registered (e.g. React StrictMode): remove it now,
            // otherwise the confirmation would be asked twice.
            if (disposed) safeUnlisten(fn);
            else unlisten = fn;
          },
          () => {},
        );
    } catch {
      // Not running inside Tauri (browser tests).
    }
    return () => {
      disposed = true;
      safeUnlisten(unlisten);
    };
  }, [whisperRunning, downloadRunning, t]);

  const badge = (job: { running: boolean; percent: number | null }) =>
    job.running ? (job.percent != null ? `${Math.floor(job.percent)}%` : "…") : undefined;
  const badges: Partial<Record<Section, string>> = {
    transcript: badge(whisper.job),
    download: badge(download.job),
  };

  return (
    <div className="flex h-full flex-col">
      <UpdateBanner updater={updater} jobRunning={whisper.job.running || download.job.running} />
      <div className="min-h-0 flex-1">
        {boot.phase === "checking" && (
          <p
            role="status"
            data-testid="boot-checking"
            className="flex h-full items-center justify-center text-sm text-neutral-500"
          >
            {t("setup.checking")}
          </p>
        )}
        {boot.phase === "error" && (
          <div className="p-8">
            <ErrorBox error={boot.error} />
          </div>
        )}
        {boot.phase === "setup" && (
          <SetupScreen initial={boot.statuses} onDone={() => setBoot({ phase: "ready" })} />
        )}
        {boot.phase === "ready" && (
          <div className="flex h-full bg-neutral-50 text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100">
            <Sidebar current={section} onSelect={setSection} badges={badges} />
            <main className="flex-1 overflow-y-auto p-8" aria-label={t(`nav.${section}`)}>
              {/* Pages stay mounted (hidden) so their state survives navigation. */}
              <div hidden={section !== "transcript"}>
                <TranscriptPage whisper={whisper} />
              </div>
              <div hidden={section !== "download"}>
                <DownloadPage download={download} />
              </div>
              {section === "settings" && <SettingsPage updater={updater} />}
            </main>
          </div>
        )}
      </div>
    </div>
  );
}
