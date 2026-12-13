import { useTranslation } from "react-i18next";
import { formatBytes, TOOLS, type Tool, type ToolStatus } from "@/lib/api";
import type { Progress } from "./useInstaller";

interface Props {
  statuses: ToolStatus[];
  progress?: Partial<Record<Tool, Progress>>;
  /** Show path, origin and problems (Settings). */
  detailed?: boolean;
}

export function ToolList({ statuses, progress = {}, detailed = false }: Props) {
  const ordered = TOOLS.map((t) => statuses.find((s) => s.tool === t)).filter((s): s is ToolStatus => !!s);
  return (
    <ul className="flex flex-col divide-y divide-neutral-200 rounded-lg border border-neutral-200 bg-white dark:divide-neutral-800 dark:border-neutral-800 dark:bg-neutral-900">
      {ordered.map((s) => (
        <ToolRow key={s.tool} status={s} progress={progress[s.tool]} detailed={detailed} />
      ))}
    </ul>
  );
}

function ToolRow({ status, progress, detailed }: { status: ToolStatus; progress?: Progress; detailed: boolean }) {
  const { t, i18n } = useTranslation();
  const bytes = (n: number) => formatBytes(n, i18n.language);

  let label: string;
  let tone: "ok" | "busy" | "bad" | "idle" = "idle";
  let percent: number | null = null;

  if (progress?.phase === "downloading") {
    tone = "busy";
    label =
      progress.total != null
        ? t("setup.state.downloading", { done: bytes(progress.downloaded), total: bytes(progress.total) })
        : t("setup.state.downloadingNoTotal", { done: bytes(progress.downloaded) });
    percent = progress.total ? Math.min(100, (progress.downloaded / progress.total) * 100) : null;
  } else if (progress?.phase === "installing") {
    tone = "busy";
    label = t("setup.state.installing");
    percent = 100;
  } else if (progress?.phase === "failed") {
    tone = "bad";
    label = `${t("setup.state.failed")}: ${t(`errors.${progress.error.code}`)}`;
  } else if (progress?.phase === "done" || status.state === "ready") {
    tone = "ok";
    const version = progress?.phase === "done" ? progress.version : status.version;
    label =
      status.origin === "system" && progress?.phase !== "done"
        ? `${t("setup.state.found")}${version ? ` · ${version}` : ""}`
        : `${t("setup.state.ready")}${version ? ` · ${version}` : ""}`;
  } else if (status.state === "unavailable") {
    tone = "bad";
    label = t("setup.state.unavailable");
  } else {
    label = t("setup.state.waiting");
  }

  const toneClass = {
    ok: "text-green-700 dark:text-green-400",
    busy: "text-blue-700 dark:text-blue-400",
    bad: "text-red-700 dark:text-red-400",
    idle: "text-neutral-500",
  }[tone];

  return (
    <li className="flex flex-col gap-1.5 p-3" data-testid={`tool-${status.tool}`} data-tone={tone}>
      <div className="flex items-baseline justify-between gap-3">
        <div>
          <span className="font-mono text-sm font-medium">{status.tool}</span>
          <span className="ml-2 text-xs text-neutral-500">
            {status.required ? t("setup.required") : t("setup.optional")}
          </span>
          <p className="text-xs text-neutral-500">{t(`setup.desc.${status.tool}`)}</p>
        </div>
        <span className={`text-right text-sm ${toneClass}`} data-testid={`tool-${status.tool}-state`}>
          {label}
        </span>
      </div>
      {percent != null && (
        <div className="h-1.5 overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800">
          <div
            className="h-full bg-blue-600 transition-[width]"
            style={{ width: `${percent}%` }}
            role="progressbar"
            aria-valuenow={Math.round(percent)}
            aria-valuemin={0}
            aria-valuemax={100}
          />
        </div>
      )}
      {progress?.phase === "failed" && progress.error.details && (
        <details className="text-xs text-red-700 dark:text-red-300">
          <summary className="cursor-pointer">{t("errors.details")}</summary>
          <pre className="mt-1 whitespace-pre-wrap">{progress.error.details}</pre>
        </details>
      )}
      {detailed && (
        <div className="text-xs text-neutral-500">
          {status.path && (
            <p className="break-all font-mono" data-testid={`tool-${status.tool}-path`}>
              {status.path}
              {status.origin && ` (${t(`settings.tools.origin.${status.origin}`)})`}
            </p>
          )}
          {status.problem && <p className="text-amber-700 dark:text-amber-400">{status.problem}</p>}
        </div>
      )}
    </li>
  );
}
