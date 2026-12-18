import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import { api, formatBytes, MODELS, toAppError, type AppError, type ModelId, type ModelStatus } from "@/lib/api";

export function WhisperSection() {
  const { t, i18n } = useTranslation();
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [selected, setSelected] = useState<ModelId | null>(null);
  const [downloading, setDownloading] = useState<{ id: ModelId; percent: number | null } | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  const load = useCallback(
    () =>
      Promise.all([api.getModels(), api.getSettings()]).then(
        ([m, s]) => {
          setModels(m);
          setSelected(s.whisperModel);
        },
        (e) => setError(toAppError(e)),
      ),
    [],
  );
  useEffect(() => {
    void load();
  }, [load]);

  const select = async (id: ModelId) => {
    setError(null);
    try {
      setSelected((await api.setWhisperModel(id)).whisperModel);
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const download = async (id: ModelId) => {
    setError(null);
    setDownloading({ id, percent: 0 });
    try {
      const m = await api.downloadModel(id, (p) =>
        setDownloading({ id, percent: p.total ? (p.downloaded / p.total) * 100 : null }),
      );
      setModels(m);
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setDownloading(null);
    }
  };

  const remove = async (id: ModelId) => {
    setError(null);
    try {
      setModels(await api.deleteModel(id));
    } catch (e) {
      setError(toAppError(e));
    }
  };

  return (
    <section data-testid="whisper-section" className="flex flex-col gap-3">
      <div>
        <h2 className="text-lg font-semibold">{t("settings.whisper.title")}</h2>
        <p className="text-sm text-neutral-500">{t("settings.whisper.hint")}</p>
      </div>
      <ul className="flex flex-col divide-y divide-neutral-200 rounded-lg border border-neutral-200 bg-white dark:divide-neutral-800 dark:border-neutral-800 dark:bg-neutral-900">
        {MODELS.map((id) => {
          const m = models.find((x) => x.id === id);
          const busy = downloading?.id === id;
          return (
            <li key={id} className="flex flex-col gap-2 p-3" data-testid={`model-${id}`}>
              <div className="flex items-start gap-3">
                <input
                  type="radio"
                  name="whisper-model"
                  className="mt-1"
                  data-testid={`model-${id}-select`}
                  checked={selected === id}
                  onChange={() => void select(id)}
                  aria-label={t(`settings.whisper.models.${id}.name`)}
                />
                <div className="flex-1">
                  <p className="text-sm font-medium">
                    {t(`settings.whisper.models.${id}.name`)}
                    {m && <span className="ml-2 text-xs font-normal text-neutral-500">{formatBytes(m.sizeBytes, i18n.language)}</span>}
                    {m?.installed && (
                      <span className="ml-2 text-xs font-normal text-green-700 dark:text-green-400" data-testid={`model-${id}-installed`}>
                        ✓ {t("settings.whisper.installed")}
                      </span>
                    )}
                  </p>
                  <p className="text-xs text-neutral-500">{t(`settings.whisper.models.${id}.desc`)}</p>
                </div>
                {m && !m.installed && (
                  <Button onClick={() => void download(id)} disabled={downloading != null} data-testid={`model-${id}-download`}>
                    {t("settings.whisper.download")}
                  </Button>
                )}
                {m?.installed && (
                  <Button onClick={() => void remove(id)} disabled={downloading != null} data-testid={`model-${id}-delete`}>
                    {t("settings.whisper.delete")}
                  </Button>
                )}
              </div>
              {busy && (
                <div className="h-1.5 overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800">
                  <div
                    className="h-full bg-blue-600 transition-[width]"
                    style={{ width: `${downloading.percent ?? 0}%` }}
                    role="progressbar"
                    aria-valuenow={Math.floor(downloading.percent ?? 0)}
                    aria-valuemin={0}
                    aria-valuemax={100}
                  />
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {error && <ErrorBox error={error} />}
    </section>
  );
}
