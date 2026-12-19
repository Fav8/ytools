import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import type { AppUpdater } from "@/features/update/useAppUpdate";
import { api } from "@/lib/api";

export function UpdateSection({ updater }: { updater: AppUpdater }) {
  const { t } = useTranslation();
  const [version, setVersion] = useState<string | null>(null);
  const { available, checking, upToDate, installing, error } = updater.state;

  useEffect(() => {
    api.getAppVersion().then(setVersion, () => {});
  }, []);

  return (
    <section data-testid="update-section" className="flex flex-col items-start gap-3">
      <h2 className="text-lg font-semibold">{t("update.title")}</h2>
      {version && (
        <p data-testid="app-version" className="text-sm">
          {t("update.current", { version })}
        </p>
      )}
      <Button data-testid="update-check" disabled={checking || installing} onClick={() => void updater.check()}>
        {t(checking ? "update.checking" : "update.check")}
      </Button>
      {upToDate && (
        <p role="status" data-testid="update-none" className="text-sm text-neutral-700 dark:text-neutral-300">
          {t("update.upToDate")}
        </p>
      )}
      {/* With an update available the banner reports the error. */}
      {error && !available && <ErrorBox error={error} />}
    </section>
  );
}
