/**
 * Typed wrappers over the Tauri commands. Types mirror the Rust structs (camelCase via serde).
 */
import { getVersion } from "@tauri-apps/api/app";
import { Channel, invoke } from "@tauri-apps/api/core";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { open, save } from "@tauri-apps/plugin-dialog";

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
  | "unsupported"
  | "download_failed"
  | "checksum_mismatch"
  | "tool_failed"
  | "cancelled"
  | "busy"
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

export type Tool = "yt-dlp" | "deno" | "ffmpeg" | "whisper-cli";
export const TOOLS: Tool[] = ["yt-dlp", "deno", "ffmpeg", "whisper-cli"];

export interface ToolStatus {
  tool: Tool;
  state: "ready" | "missing" | "unavailable";
  origin: "internal" | "system" | null;
  path: string | null;
  version: string | null;
  required: boolean;
  installable: boolean;
  problem: string | null;
}

export type SetupEvent =
  | { event: "started"; tool: Tool }
  | { event: "progress"; tool: Tool; downloaded: number; total: number | null }
  | { event: "installing"; tool: Tool }
  | { event: "done"; tool: Tool; version: string | null }
  | { event: "failed"; tool: Tool; error: AppError };

export type ModelId = "base" | "small" | "large-v3-turbo";
export const MODELS: ModelId[] = ["base", "small", "large-v3-turbo"];

export interface AppSettings {
  allowSystemTools: boolean;
  lastYtdlpCheck: number | null;
  whisperModel: ModelId;
  /** null = the system Downloads folder */
  downloadDir: string | null;
}

export interface ModelStatus {
  id: ModelId;
  sizeBytes: number;
  installed: boolean;
}

export type WhisperStage = "downloadingModel" | "downloadingAudio" | "converting" | "transcribing";

export type WhisperEvent =
  | { event: "stage"; stage: WhisperStage }
  | { event: "progress"; stage: WhisperStage; percent: number }
  | { event: "segment"; segment: Segment }
  | { event: "language"; language: string }
  | { event: "gpuFallback" };

export interface WhisperRequest {
  url: string;
  model: ModelId | null;
  /** null = auto-detect */
  language: string | null;
}

export interface ModelProgress {
  downloaded: number;
  total: number | null;
}

export type DownloadKind = "video" | "audio";

export interface DownloadRequest {
  url: string;
  kind: DownloadKind;
  folder: string;
}

export type DownloadEvent =
  | {
      event: "info";
      title: string;
      channel: string | null;
      durationSecs: number | null;
      thumbnail: string | null;
    }
  | { event: "progress"; percent: number; speed: number | null }
  | { event: "processing" };

export interface DownloadedFile {
  path: string;
  sizeBytes: number;
}

export interface YtDlpUpdate {
  updated: boolean;
  version: string | null;
}

export interface AppUpdate {
  version: string;
}

/** Tools the setup screen must install before the app can be used. */
export function toolsToInstall(statuses: ToolStatus[]): Tool[] {
  return statuses.filter((s) => s.state === "missing" && s.installable).map((s) => s.tool);
}

/** The core feature (transcript from subtitles) works. */
export function requiredReady(statuses: ToolStatus[]): boolean {
  return statuses.filter((s) => s.required).every((s) => s.state === "ready");
}

function channel<T>(onEvent: (e: T) => void): Channel<T> {
  const ch = new Channel<T>();
  ch.onmessage = onEvent;
  return ch;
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

  getToolStatuses: () => call<ToolStatus[]>("get_tool_statuses"),
  installTools: (tools: Tool[], onEvent: (e: SetupEvent) => void) =>
    call<ToolStatus[]>("install_tools", { tools, onEvent: channel(onEvent) }),
  updateYtdlp: (onEvent: (e: SetupEvent) => void = () => {}) =>
    call<YtDlpUpdate>("update_ytdlp", { onEvent: channel(onEvent) }),
  getSettings: () => call<AppSettings>("get_settings"),
  setAllowSystemTools: (allow: boolean) => call<AppSettings>("set_allow_system_tools", { allow }),

  transcribeWithWhisper: (request: WhisperRequest, onEvent: (e: WhisperEvent) => void) =>
    call<Transcript>("transcribe_with_whisper", { request, onEvent: channel(onEvent) }),
  cancelWhisper: () => call<boolean>("cancel_whisper"),
  getModels: () => call<ModelStatus[]>("get_models"),
  downloadModel: (model: ModelId, onProgress: (p: ModelProgress) => void) =>
    call<ModelStatus[]>("download_model", { model, onProgress: channel(onProgress) }),
  deleteModel: (model: ModelId) => call<ModelStatus[]>("delete_model", { model }),
  setWhisperModel: (model: ModelId) => call<AppSettings>("set_whisper_model", { model }),

  startDownload: (request: DownloadRequest, onEvent: (e: DownloadEvent) => void) =>
    call<DownloadedFile>("start_download", { request, onEvent: channel(onEvent) }),
  cancelDownload: () => call<boolean>("cancel_download"),
  getDownloadDir: () => call<string | null>("get_download_dir"),
  setDownloadDir: (path: string) => call<AppSettings>("set_download_dir", { path }),
  /** Returns the chosen folder, or null if the user cancelled. */
  folderDialog: (defaultPath: string | null) => open({ directory: true, defaultPath: defaultPath ?? undefined }),
  /** Opens the file manager with the file selected. */
  revealFile: (path: string) => revealItemInDir(path),

  getAppVersion: () => getVersion(),
  /** The newer ytools available, or null. */
  checkAppUpdate: () => call<AppUpdate | null>("check_app_update"),
  /** Restarts ytools on success. */
  installAppUpdate: (onProgress: (p: ModelProgress) => void) =>
    call<void>("install_app_update", { onProgress: channel(onProgress) }),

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

/** "12,3 MB" (Italian) / "12.3 MB" (English) */
export function formatBytes(bytes: number, locale: string): string {
  if (bytes < 1024 * 1024) return `${Math.max(0, Math.round(bytes / 1024))} KB`;
  const mb = new Intl.NumberFormat(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return `${mb.format(bytes / (1024 * 1024))} MB`;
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
