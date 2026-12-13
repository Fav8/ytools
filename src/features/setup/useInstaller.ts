import { useCallback, useState } from "react";
import { api, toAppError, type AppError, type SetupEvent, type Tool, type ToolStatus } from "@/lib/api";

export type Progress =
  | { phase: "queued" }
  | { phase: "downloading"; downloaded: number; total: number | null }
  | { phase: "installing" }
  | { phase: "done"; version: string | null }
  | { phase: "failed"; error: AppError };

/** Folds a stream of setup events into per-tool progress. */
export function applyEvent(progress: Partial<Record<Tool, Progress>>, e: SetupEvent): Partial<Record<Tool, Progress>> {
  const next = { ...progress };
  switch (e.event) {
    case "started":
      next[e.tool] = { phase: "downloading", downloaded: 0, total: null };
      break;
    case "progress":
      next[e.tool] = { phase: "downloading", downloaded: e.downloaded, total: e.total };
      break;
    case "installing":
      next[e.tool] = { phase: "installing" };
      break;
    case "done":
      next[e.tool] = { phase: "done", version: e.version };
      break;
    case "failed":
      next[e.tool] = { phase: "failed", error: e.error };
      break;
  }
  return next;
}

export function useInstaller(onFinished: (statuses: ToolStatus[]) => void) {
  const [progress, setProgress] = useState<Partial<Record<Tool, Progress>>>({});
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const install = useCallback(
    async (tools: Tool[]) => {
      setRunning(true);
      setError(null);
      setProgress(Object.fromEntries(tools.map((t) => [t, { phase: "queued" }])));
      try {
        const statuses = await api.installTools(tools, (e) => setProgress((p) => applyEvent(p, e)));
        onFinished(statuses);
      } catch (e) {
        setError(toAppError(e));
      } finally {
        setRunning(false);
      }
    },
    [onFinished],
  );

  const failed = Object.values(progress).some((p) => p?.phase === "failed");
  return { progress, running, error, failed, install };
}
