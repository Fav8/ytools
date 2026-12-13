import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import {
  api,
  EXPORT_FORMATS,
  formatTimestamp,
  safeFileName,
  timestampUrl,
  toAppError,
  type AppError,
  type ExportFormat,
  type ExportMeta,
  type Transcript,
  type VideoInfo,
} from "@/lib/api";
import { ErrorBox } from "@/components/ErrorBox";

interface Props {
  transcript: Transcript;
  info: VideoInfo;
}

export function TranscriptView({ transcript, info }: Props) {
  const { t } = useTranslation();
  const [showTimestamps, setShowTimestamps] = useState(true);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  const meta: ExportMeta = { title: info.title, url: info.url, videoId: info.id };
  const words = transcript.paragraphs.reduce((n, p) => n + p.text.split(/\s+/).filter(Boolean).length, 0);

  const flash = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 3000);
  };

  const copyAll = async () => {
    setError(null);
    try {
      const text = await api.renderTranscript(transcript, "txt", meta, { timestamps: showTimestamps, header: false });
      await navigator.clipboard.writeText(text);
      flash(t("transcript.copied"));
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const exportAs = async (format: ExportFormat) => {
    setError(null);
    try {
      const path = await api.saveDialog(safeFileName(info.title, format), format);
      if (!path) return;
      await api.exportTranscript(path, transcript, format, meta, { timestamps: showTimestamps, header: true });
      flash(t("transcript.exported", { path }));
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const sourceLabel =
    transcript.source.kind === "youtubeManual"
      ? t("transcript.sourceManual")
      : transcript.source.kind === "youtubeAuto"
        ? t("transcript.sourceAuto")
        : t("transcript.sourceWhisper", { model: transcript.source.model });

  return (
    <section data-testid="transcript-view" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <span className="rounded-full bg-neutral-200 px-2.5 py-1 text-xs dark:bg-neutral-800" data-testid="transcript-source">
          {sourceLabel}
        </span>
        <span className="text-xs text-neutral-500" data-testid="transcript-stats">
          {t("transcript.stats", { paragraphs: transcript.paragraphs.length, words })}
        </span>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              data-testid="toggle-timestamps"
              checked={showTimestamps}
              onChange={(e) => setShowTimestamps(e.target.checked)}
            />
            {t("transcript.showTimestamps")}
          </label>
          <Button variant="primary" onClick={copyAll} data-testid="copy-all">
            {t("transcript.copy")}
          </Button>
          <div className="flex items-center gap-1" role="group" aria-label={t("transcript.export")}>
            <span className="text-sm text-neutral-500">{t("transcript.export")}:</span>
            {EXPORT_FORMATS.map((f) => (
              <Button key={f} onClick={() => exportAs(f)} data-testid={`export-${f}`} className="px-2 py-1 text-xs">
                .{f}
              </Button>
            ))}
          </div>
        </div>
      </div>

      {notice && (
        <p role="status" data-testid="notice" className="text-sm text-green-700 dark:text-green-400">
          {notice}
        </p>
      )}
      {error && <ErrorBox error={error} />}

      <article className="flex flex-col gap-4 rounded-lg border border-neutral-200 bg-white p-5 leading-relaxed dark:border-neutral-800 dark:bg-neutral-900">
        {transcript.paragraphs.map((p) => (
          <p key={p.startMs} data-testid="paragraph">
            {showTimestamps && (
              <button
                type="button"
                data-testid="timestamp"
                onClick={() => api.openUrl(timestampUrl(info.id, p.startMs))}
                title={t("transcript.openAt", { time: formatTimestamp(p.startMs) })}
                className="mr-2 font-mono text-xs text-blue-600 hover:underline dark:text-blue-400"
              >
                [{formatTimestamp(p.startMs)}]
              </button>
            )}
            {p.text}
          </p>
        ))}
      </article>
    </section>
  );
}
