/**
 * Typed wrappers over the Tauri commands. Types mirror the Rust structs (camelCase via serde).
 */
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { save } from "@tauri-apps/plugin-dialog";

export type ErrorCode =
  | "invalid_url"
  | "login_required"
  | "age_restricted"
  | "private_video"
  | "geo_blocked"
  | "bot_check"
  | "unavailable"
  | "network"
  | "no_subtitles"
  | "tool_missing"
  | "tool_failed"
  | "cancelled"
  | "io"
  | "internal";

export interface AppError {
  code: ErrorCode;
  message: string;
  details: string | null;
}

export interface SubtitleTrack {
  key: string;
  lang: string;
  name: string;
  auto: boolean;
}

export interface VideoInfo {
  id: string;
  title: string;
  channel: string | null;
  durationSecs: number | null;
  thumbnail: string | null;
  language: string | null;
  url: string;
  isLive: boolean;
  tracks: SubtitleTrack[];
  defaultTrack: number | null;
}

export interface Segment {
  startMs: number;
  endMs: number;
  text: string;
}

export type Paragraph = Segment;

export type TranscriptSource =
  | { kind: "youtubeManual"; lang: string }
  | { kind: "youtubeAuto"; lang: string }
  | { kind: "whisper"; model: string };

export interface Transcript {
  source: TranscriptSource;
  language: string | null;
  segments: Segment[];
  paragraphs: Paragraph[];
}

export type ExportFormat = "txt" | "md" | "srt" | "vtt";
export const EXPORT_FORMATS: ExportFormat[] = ["txt", "md", "srt", "vtt"];

export interface ExportMeta {
  title: string | null;
  url: string | null;
  videoId: string | null;
}

export interface ExportOptions {
  timestamps: boolean;
  header: boolean;
}

/** Normalizes anything thrown by `invoke` into an `AppError`. */
export function toAppError(e: unknown): AppError {
  if (e && typeof e === "object" && "code" in e && "message" in e) return e as AppError;
  return { code: "internal", message: String(e), details: null };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toAppError(e);
  }
}

export const api = {
  getVideoInfo: (url: string) => call<VideoInfo>("get_video_info", { url }),
  getYoutubeTranscript: (url: string, track: SubtitleTrack) =>
    call<Transcript>("get_youtube_transcript", { url, track }),
  renderTranscript: (transcript: Transcript, format: ExportFormat, meta: ExportMeta, options: ExportOptions) =>
    call<string>("render_transcript", { transcript, format, meta, options }),
  exportTranscript: (
    path: string,
    transcript: Transcript,
    format: ExportFormat,
    meta: ExportMeta,
    options: ExportOptions,
  ) => call<void>("export_transcript", { path, transcript, format, meta, options }),

  openUrl: (url: string) => openUrl(url),
  /** Returns the chosen path, or null if the user cancelled. */
  saveDialog: (defaultPath: string, format: ExportFormat) =>
    save({ defaultPath, filters: [{ name: format.toUpperCase(), extensions: [format] }] }),
};

export function timestampUrl(videoId: string, ms: number): string {
  return `https://www.youtube.com/watch?v=${videoId}&t=${Math.floor(ms / 1000)}s`;
}

/** `MM:SS` under one hour, `H:MM:SS` above — same as the Rust `time::label`. */
export function formatTimestamp(ms: number): string {
  const total = Math.floor(ms / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

/** Turns a video title into a safe file name (Windows-forbidden characters removed). */
export function safeFileName(title: string, ext: string): string {
  const base = title
    // Control characters are forbidden in Windows file names: stripping them is the point.
    // eslint-disable-next-line no-control-regex
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/[. ]+$/, "")
    .slice(0, 120);
  return `${base || "transcript"}.${ext}`;
}
