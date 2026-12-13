import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import { requiredReady, toolsToInstall, type ToolStatus } from "@/lib/api";
import { ToolList } from "./ToolList";
import { useInstaller } from "./useInstaller";

interface Props {
  initial: ToolStatus[];
  onDone: (statuses: ToolStatus[]) => void;
}

/** Shown on first run (or whenever a tool is missing) before the rest of the app. */
export function SetupScreen({ initial, onDone }: Props) {
  const { t } = useTranslation();
  const [statuses, setStatuses] = useState(initial);
  const [attempted, setAttempted] = useState(false);
  const onFinished = useCallback((s: ToolStatus[]) => setStatuses(s), []);
  const { progress, running, error, install } = useInstaller(onFinished);

  const missing = toolsToInstall(statuses);
  const ready = requiredReady(statuses);
  const allDone = missing.length === 0;

  const start = () => {
    setAttempted(true);
    void install(missing);
  };

  return (
    <div className="flex h-full items-start justify-center overflow-y-auto bg-neutral-50 p-8 dark:bg-neutral-950" data-testid="setup-screen">
      <div className="flex w-full max-w-2xl flex-col gap-5">
        <header>
          <h1 className="text-2xl font-semibold tracking-tight">{t("setup.title")}</h1>
          <p className="mt-2 text-sm text-neutral-600 dark:text-neutral-400">{t("setup.intro")}</p>
        </header>

        <ToolList statuses={statuses} progress={progress} />

        {error && <ErrorBox error={error} />}
        {attempted && !running && !allDone && (
          <p role="alert" data-testid="setup-failed" className="text-sm text-red-700 dark:text-red-400">
            {ready ? t("setup.someFailed") : t("setup.requiredFailed")}
          </p>
        )}
        {attempted && !running && allDone && (
          <p role="status" data-testid="setup-done" className="text-sm text-green-700 dark:text-green-400">
            {t("setup.allDone")}
          </p>
        )}

        <div className="flex justify-end gap-2">
          {!allDone && ready && !running && (
            <Button onClick={() => onDone(statuses)} data-testid="setup-skip">
              {t("setup.skip")}
            </Button>
          )}
          {allDone ? (
            <Button variant="primary" onClick={() => onDone(statuses)} data-testid="setup-continue">
              {t("setup.continue")}
            </Button>
          ) : (
            <Button variant="primary" onClick={start} disabled={running} data-testid="setup-install">
              {attempted ? t("setup.retry") : t("setup.install")}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
