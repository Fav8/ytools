import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/Button";
import { formatTimestamp, type ModelId } from "@/lib/api";
import { estimateRemaining, type WhisperJob } from "./useWhisperJob";

/** "3 min" / "45 s" */
export function formatDuration(ms: number): string {
  const s = Math.max(1, Math.round(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

interface Props {
  job: WhisperJob;
  model: ModelId;
  onCancel: () => void;
}

export function WhisperProgress({ job, model, onCancel }: Props) {
  const { t } = useTranslation();
  // Re-render every second so the estimate keeps moving between progress events.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const remaining = estimateRemaining(job, now);
  const percent = job.percent ?? 0;

  return (
    <section
      data-testid="whisper-progress"
      className="flex flex-col gap-3 rounded-lg border border-blue-200 bg-blue-50 p-4 dark:border-blue-900 dark:bg-blue-950"
    >
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm font-medium" data-testid="whisper-stage">
          {job.stage ? t(`whisper.stage.${job.stage}`, { model }) : t("whisper.stage.downloadingAudio")}
          {job.percent != null && ` ${Math.floor(percent)}%`}
        </p>
        <Button onClick={onCancel} data-testid="whisper-cancel">
          {t("whisper.cancel")}
        </Button>
      </div>
      <div className="h-2 overflow-hidden rounded-full bg-blue-100 dark:bg-blue-900">
        <div
          className="h-full bg-blue-600 transition-[width]"
          style={{ width: `${percent}%` }}
          role="progressbar"
          aria-valuenow={Math.floor(percent)}
          aria-valuemin={0}
          aria-valuemax={100}
        />
      </div>
      {job.stage === "transcribing" && (
        <p className="text-xs text-neutral-600 dark:text-neutral-400" data-testid="whisper-eta">
          {remaining != null ? t("whisper.eta", { time: formatDuration(remaining) }) : t("whisper.etaUnknown")}
        </p>
      )}
      {job.gpuFallback && (
        <p className="text-xs text-amber-700 dark:text-amber-400" data-testid="whisper-gpu-fallback">
          {t("whisper.gpuFallback")}
        </p>
      )}
      {job.segments.length > 0 && (
        <div data-testid="whisper-preview">
          <p className="mb-1 text-xs font-medium text-neutral-500">{t("whisper.preview")}</p>
          <div className="max-h-64 overflow-y-auto rounded bg-white p-3 text-sm leading-relaxed dark:bg-neutral-900">
            {job.segments.map((s) => (
              <p key={s.startMs} data-testid="whisper-segment">
                <span className="mr-2 font-mono text-xs text-neutral-400">[{formatTimestamp(s.startMs)}]</span>
                {s.text}
              </p>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
