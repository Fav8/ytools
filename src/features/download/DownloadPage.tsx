import { useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import { PageHeader } from "@/components/PageHeader";
import { VideoCard } from "@/features/transcript/VideoCard";
import { api, formatBytes, toAppError, type AppError, type DownloadKind } from "@/lib/api";
import { notify } from "@/lib/notify";
import type { DownloadJob, useDownloadJob } from "./useDownloadJob";

const KINDS: DownloadKind[] = ["video", "audio"];

interface Props {
  download: ReturnType<typeof useDownloadJob>;
}

export function DownloadPage({ download }: Props) {
  const { t, i18n } = useTranslation();
  const { job } = download;
  const [url, setUrl] = useState("");
  const [kind, setKind] = useState<DownloadKind>("video");
  const [folder, setFolder] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  useEffect(() => {
    api.getDownloadDir().then(setFolder, () => {});
  }, []);

  const changeFolder = async () => {
    setError(null);
    try {
      const chosen = await api.folderDialog(folder);
      if (!chosen) return;
      setFolder(chosen);
      await api.setDownloadDir(chosen);
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!folder) return;
    setError(null);
    const outcome = await download.start({ url: url.trim(), kind, folder });
    if (!outcome.cancelled) void notify(outcome.ok ? t("download.notifyDone") : t("download.notifyFailed"), outcome.title);
  };

  const reveal = (path: string) => {
    setError(null);
    api.revealFile(path).catch((e) => setError(toAppError(e)));
  };

  return (
    <section data-testid="page-download" className="mx-auto flex max-w-4xl flex-col gap-5">
      <PageHeader title={t("download.title")} subtitle={t("download.subtitle")} />

      <form onSubmit={submit} className="flex flex-col gap-4">
        <div className="flex gap-2">
          <label className="sr-only" htmlFor="download-url">
            {t("download.urlLabel")}
          </label>
          <input
            id="download-url"
            data-testid="download-url"
            type="text"
            inputMode="url"
            autoComplete="off"
            spellCheck={false}
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder={t("transcript.urlPlaceholder")}
            className="flex-1 rounded-md border border-neutral-300 bg-white px-3 py-2 text-sm outline-none focus:border-neutral-500 dark:border-neutral-700 dark:bg-neutral-900"
          />
          <Button
            type="submit"
            variant="primary"
            disabled={job.running || url.trim() === "" || !folder}
            data-testid="download-submit"
          >
            {t("download.submit")}
          </Button>
        </div>

        <fieldset disabled={job.running} className="grid grid-cols-2 gap-3">
          <legend className="mb-2 text-sm">{t("download.kind")}</legend>
          {KINDS.map((k) => (
            <label
              key={k}
              className={`flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm ${
                kind === k
                  ? "border-neutral-900 bg-white dark:border-white dark:bg-neutral-900"
                  : "border-neutral-200 dark:border-neutral-800"
              }`}
            >
              <input
                type="radio"
                name="download-kind"
                className="mt-0.5"
                checked={kind === k}
                onChange={() => setKind(k)}
                data-testid={`download-kind-${k}`}
              />
              <span>
                <span className="block font-medium">{k === "video" ? t("download.video") : t("download.audio")}</span>
                <span className="text-xs text-neutral-500">
                  {k === "video" ? t("download.videoHint") : t("download.audioHint")}
                </span>
              </span>
            </label>
          ))}
        </fieldset>

        <div className="flex items-center gap-3 text-sm">
          <span>{t("download.folder")}</span>
          <span data-testid="download-folder" title={folder ?? undefined} className="min-w-0 flex-1 truncate text-neutral-500">
            {folder ?? t("download.noFolder")}
          </span>
          <Button onClick={() => void changeFolder()} disabled={job.running} data-testid="download-change-folder">
            {t("download.change")}
          </Button>
        </div>
      </form>

      {error && <ErrorBox error={error} />}
      {job.info && <VideoCard info={job.info} />}
      {job.running && <Progress job={job} locale={i18n.language} onCancel={download.cancel} />}

      {job.file && (
        <div
          role="status"
          data-testid="download-done"
          className="flex items-center gap-3 rounded-lg border border-green-200 bg-green-50 p-4 text-sm dark:border-green-900 dark:bg-green-950"
        >
          <div className="min-w-0 flex-1">
            <p className="font-medium">
              {t("download.done")} · {formatBytes(job.file.sizeBytes, i18n.language)}
            </p>
            <p className="mt-1 break-all text-xs text-neutral-600 dark:text-neutral-400">{job.file.path}</p>
          </div>
          <Button onClick={() => reveal(job.file!.path)} data-testid="download-reveal">
            {t("download.reveal")}
          </Button>
        </div>
      )}
      {job.error?.code === "cancelled" && (
        <p role="status" data-testid="download-cancelled" className="text-sm text-neutral-600 dark:text-neutral-400">
          {t("download.cancelled")}
        </p>
      )}
      {job.error && job.error.code !== "cancelled" && <ErrorBox error={job.error} />}
    </section>
  );
}

function Progress({ job, locale, onCancel }: { job: DownloadJob; locale: string; onCancel: () => void }) {
  const { t } = useTranslation();
  const percent = Math.floor(job.percent ?? 0);
  const stage = job.processing
    ? job.kind === "audio"
      ? t("download.processingAudio")
      : t("download.processingVideo")
    : job.percent != null
      ? `${t("download.downloading")} ${percent}%`
      : t("download.preparing");

  return (
    <section
      data-testid="download-progress"
      className="flex flex-col gap-3 rounded-lg border border-blue-200 bg-blue-50 p-4 dark:border-blue-900 dark:bg-blue-950"
    >
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm font-medium" data-testid="download-stage">
          {stage}
        </p>
        <Button onClick={onCancel} data-testid="download-cancel">
          {t("download.cancel")}
        </Button>
      </div>
      <div className="h-2 overflow-hidden rounded-full bg-blue-100 dark:bg-blue-900">
        <div
          className="h-full bg-blue-600 transition-[width]"
          style={{ width: `${percent}%` }}
          role="progressbar"
          aria-valuenow={percent}
          aria-valuemin={0}
          aria-valuemax={100}
        />
      </div>
      {job.speed != null && (
        <p className="text-xs text-neutral-600 dark:text-neutral-400" data-testid="download-speed">
          {t("download.speed", { speed: formatBytes(job.speed, locale) })}
        </p>
      )}
    </section>
  );
}
