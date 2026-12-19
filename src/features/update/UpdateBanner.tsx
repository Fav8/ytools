import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import type { AppUpdater } from "./useAppUpdate";

/** Shown above every screen, so that even a ytools stuck in the setup can be updated. */
export function UpdateBanner({ updater, jobRunning }: { updater: AppUpdater; jobRunning: boolean }) {
  const { t } = useTranslation();
  const [dismissed, setDismissed] = useState<string | null>(null);
  const { available, installing, percent, error } = updater.state;
  if (!available || (dismissed === available && !installing)) return null;

  return (
    <div
      data-testid="update-banner"
      className="flex flex-col gap-2 border-b border-sky-200 bg-sky-50 px-4 py-2 text-sm text-sky-950 dark:border-sky-900 dark:bg-sky-950 dark:text-sky-100"
    >
      <div className="flex flex-wrap items-center gap-3">
        <p role="status" className="flex-1">
          {installing
            ? percent != null
              ? t("update.downloading", { percent: Math.floor(percent) })
              : t("update.preparing")
            : t("update.available", { version: available })}
          {!installing && jobRunning && <span className="block text-xs opacity-80">{t("update.waitForJob")}</span>}
        </p>
        {!installing && (
          <>
            <Button data-testid="update-later" onClick={() => setDismissed(available)}>
              {t("update.later")}
            </Button>
            <Button variant="primary" data-testid="update-install" disabled={jobRunning} onClick={() => void updater.install()}>
              {t("update.install")}
            </Button>
          </>
        )}
      </div>
      {error && <ErrorBox error={error} />}
    </div>
  );
}
