import { useCallback, useRef, useState } from "react";
import {
  api,
  toAppError,
  type AppError,
  type DownloadEvent,
  type DownloadedFile,
  type DownloadKind,
  type DownloadRequest,
} from "@/lib/api";

type Info = Omit<Extract<DownloadEvent, { event: "info" }>, "event">;

export interface DownloadJob {
  running: boolean;
  kind: DownloadKind | null;
  info: Info | null;
  percent: number | null;
  /** Bytes per second */
  speed: number | null;
  /** Merging or converting with ffmpeg. */
  processing: boolean;
  file: DownloadedFile | null;
  error: AppError | null;
}

export const IDLE: DownloadJob = {
  running: false,
  kind: null,
  info: null,
  percent: null,
  speed: null,
  processing: false,
  file: null,
  error: null,
};

export function reduce(job: DownloadJob, e: DownloadEvent): DownloadJob {
  switch (e.event) {
    case "info":
      return {
        ...job,
        info: { title: e.title, channel: e.channel, durationSecs: e.durationSecs, thumbnail: e.thumbnail },
      };
    case "progress":
      return { ...job, percent: e.percent, speed: e.speed };
    case "processing":
      return { ...job, processing: true, speed: null };
  }
}

export interface DownloadOutcome {
  ok: boolean;
  cancelled: boolean;
  title: string;
}

export function useDownloadJob() {
  const [job, setJob] = useState<DownloadJob>(IDLE);
  const runningRef = useRef(false);

  const start = useCallback(async (request: DownloadRequest): Promise<DownloadOutcome> => {
    runningRef.current = true;
    let title = "";
    setJob({ ...IDLE, running: true, kind: request.kind });
    try {
      const file = await api.startDownload(request, (e) => {
        if (e.event === "info") title = e.title;
        setJob((j) => reduce(j, e));
      });
      setJob((j) => ({ ...j, running: false, file }));
      return { ok: true, cancelled: false, title };
    } catch (e) {
      const error = toAppError(e);
      setJob((j) => ({ ...j, running: false, error }));
      return { ok: false, cancelled: error.code === "cancelled", title };
    } finally {
      runningRef.current = false;
    }
  }, []);

  const cancel = useCallback(() => {
    void api.cancelDownload();
  }, []);

  return { job, start, cancel, runningRef };
}
