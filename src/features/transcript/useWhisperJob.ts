import { useCallback, useRef, useState } from "react";
import {
  api,
  toAppError,
  type AppError,
  type Segment,
  type Transcript,
  type WhisperEvent,
  type WhisperRequest,
  type WhisperStage,
} from "@/lib/api";

export interface WhisperJob {
  running: boolean;
  stage: WhisperStage | null;
  percent: number | null;
  /** When the current stage started (ms since epoch), for the time estimate. */
  stageStartedAt: number | null;
  segments: Segment[];
  language: string | null;
  gpuFallback: boolean;
  error: AppError | null;
}

export const IDLE: WhisperJob = {
  running: false,
  stage: null,
  percent: null,
  stageStartedAt: null,
  segments: [],
  language: null,
  gpuFallback: false,
  error: null,
};

export function reduce(job: WhisperJob, e: WhisperEvent, now: number): WhisperJob {
  switch (e.event) {
    case "stage":
      return { ...job, stage: e.stage, percent: null, stageStartedAt: now };
    case "progress":
      return e.stage === job.stage ? { ...job, percent: e.percent } : job;
    case "segment":
      return { ...job, segments: [...job.segments, e.segment] };
    case "language":
      return { ...job, language: e.language };
    case "gpuFallback":
      // The CPU run starts over: drop partial progress and segments.
      return { ...job, gpuFallback: true, percent: null, segments: [], stageStartedAt: now };
  }
}

/**
 * Remaining time in ms, extrapolated from the progress of the current stage.
 * `null` until there is enough progress for a meaningful estimate.
 */
export function estimateRemaining(job: WhisperJob, now: number): number | null {
  if (!job.running || job.percent == null || job.stageStartedAt == null) return null;
  if (job.percent < 3 || job.percent >= 100) return null;
  const elapsed = now - job.stageStartedAt;
  return (elapsed * (100 - job.percent)) / job.percent;
}

export function useWhisperJob() {
  const [job, setJob] = useState<WhisperJob>(IDLE);
  const runningRef = useRef(false);

  /** Resolves with the transcript, or null if the job failed or was cancelled. */
  const start = useCallback(async (request: WhisperRequest): Promise<Transcript | null> => {
    runningRef.current = true;
    setJob({ ...IDLE, running: true });
    try {
      const transcript = await api.transcribeWithWhisper(request, (e) => setJob((j) => reduce(j, e, Date.now())));
      setJob((j) => ({ ...j, running: false }));
      return transcript;
    } catch (e) {
      setJob((j) => ({ ...j, running: false, error: toAppError(e) }));
      return null;
    } finally {
      runningRef.current = false;
    }
  }, []);

  const cancel = useCallback(() => {
    void api.cancelWhisper();
  }, []);

  const reset = useCallback(() => setJob(IDLE), []);

  return { job, start, cancel, reset, runningRef };
}
