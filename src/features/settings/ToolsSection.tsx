import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import { api, toAppError, toolsToInstall, type AppError, type AppSettings, type ToolStatus } from "@/lib/api";
import { ToolList } from "@/features/setup/ToolList";
import { useInstaller } from "@/features/setup/useInstaller";

export function ToolsSection() {
  const { t } = useTranslation();
  const [statuses, setStatuses] = useState<ToolStatus[] | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const onFinished = useCallback((s: ToolStatus[]) => setStatuses(s), []);
  const installer = useInstaller(onFinished);

  const load = useCallback(
    () =>
      Promise.all([api.getToolStatuses(), api.getSettings()]).then(
        ([s, st]) => {
          setStatuses(s);
          setSettings(st);
          setError(null);
        },
        (e) => setError(toAppError(e)),
      ),
    [],
  );

  const refresh = () => {
    setNotice(null);
    void load();
  };

  useEffect(() => {
    void load();
  }, [load]);

  const toggleSystem = async (allow: boolean) => {
    setError(null);
    try {
      setSettings(await api.setAllowSystemTools(allow));
      setStatuses(await api.getToolStatuses());
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const updateYtdlp = async () => {
    setBusy(true);
    setNotice(t("settings.tools.updating"));
    setError(null);
    try {
      const u = await api.updateYtdlp();
      setNotice(t(u.updated ? "settings.tools.updated" : "settings.tools.upToDate", { version: u.version ?? "?" }));
      setStatuses(await api.getToolStatuses());
    } catch (e) {
      setNotice(null);
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  const missing = statuses ? toolsToInstall(statuses) : [];
  const working = busy || installer.running;

  return (
    <section data-testid="tools-section" className="flex flex-col gap-3">
      <h2 className="text-lg font-semibold">{t("settings.tools.title")}</h2>

      {settings && (
        <label className="flex items-start gap-2 text-sm">
          <input
            type="checkbox"
            className="mt-1"
            data-testid="allow-system-tools"
            checked={settings.allowSystemTools}
            disabled={working}
            onChange={(e) => void toggleSystem(e.target.checked)}
          />
          <span>
            {t("settings.tools.allowSystem")}
            <span className="block text-xs text-neutral-500">{t("settings.tools.allowSystemHint")}</span>
          </span>
        </label>
      )}

      {statuses ? (
        <ToolList statuses={statuses} progress={installer.progress} detailed />
      ) : (
        <p className="text-sm text-neutral-500">{t("setup.checking")}</p>
      )}

      {notice && (
        <p role="status" data-testid="tools-notice" className="text-sm text-neutral-700 dark:text-neutral-300">
          {notice}
        </p>
      )}
      {error && <ErrorBox error={error} />}
      {installer.error && <ErrorBox error={installer.error} />}

      <div className="flex flex-wrap gap-2">
        <Button onClick={refresh} disabled={working} data-testid="tools-refresh">
          {t("settings.tools.refresh")}
        </Button>
        <Button onClick={() => void updateYtdlp()} disabled={working} data-testid="update-ytdlp">
          {t("settings.tools.updateYtdlp")}
        </Button>
        {missing.length > 0 && (
          <Button variant="primary" onClick={() => void installer.install(missing)} disabled={working} data-testid="tools-install-missing">
            {t("settings.tools.installMissing")}
          </Button>
        )}
      </div>
    </section>
  );
}
