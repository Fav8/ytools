/** Sample backend data shared by component tests (Vitest) and UI E2E tests (Playwright). */
import type { SetupEvent, ToolStatus, Transcript, VideoInfo } from "@/lib/api";

export const VIDEO_URL = "https://youtu.be/YtnTx5MqlRM";

export const infoAutoOnly: VideoInfo = {
  id: "YtnTx5MqlRM",
  title: "RIVOLUZIONE FRANCESE: i Fatti Importanti da Sapere (Riassunto)",
  channel: "Scuola Easy",
  durationSecs: 598,
  thumbnail: null,
  language: "it",
  url: "https://www.youtube.com/watch?v=YtnTx5MqlRM",
  isLive: false,
  tracks: [
    { key: "en-US-orig", lang: "en-US", name: "English (United States) (Original)", auto: true },
    { key: "it-orig", lang: "it", name: "Italian (Original)", auto: true },
  ],
  defaultTrack: 1,
};

export const infoNoSubs: VideoInfo = {
  ...infoAutoOnly,
  id: "NoSubs12345",
  title: "Silent cooking ASMR",
  url: "https://www.youtube.com/watch?v=NoSubs12345",
  tracks: [],
  defaultTrack: null,
};

export const transcriptIt: Transcript = {
  source: { kind: "youtubeAuto", lang: "it" },
  language: "it",
  segments: [
    { startMs: 399, endMs: 2679, text: "I fatti importanti da sapere sulla" },
    { startMs: 2679, endMs: 4920, text: "Rivoluzione francese." },
    { startMs: 65000, endMs: 67000, text: "Le cause della crisi." },
  ],
  paragraphs: [
    { startMs: 399, endMs: 4920, text: "I fatti importanti da sapere sulla Rivoluzione francese." },
    { startMs: 65000, endMs: 67000, text: "Le cause della crisi." },
  ],
};

export const transcriptEn: Transcript = {
  source: { kind: "youtubeAuto", lang: "en-US" },
  language: "en-US",
  segments: [{ startMs: 0, endMs: 2000, text: "The important facts." }],
  paragraphs: [{ startMs: 0, endMs: 2000, text: "The important facts." }],
};

const status = (tool: ToolStatus["tool"], over: Partial<ToolStatus> = {}): ToolStatus => ({
  tool,
  state: "ready",
  origin: "internal",
  path: `C:\\Users\\me\\AppData\\Local\\it.ytools.app\\bin\\${tool}.exe`,
  version: { "yt-dlp": "2026.12.12", deno: "2.9.9", ffmpeg: "n8.1", "whisper-cli": "b5907" }[tool],
  required: tool === "yt-dlp" || tool === "deno",
  installable: true,
  problem: null,
  ...over,
});

export const allReady: ToolStatus[] = [status("yt-dlp"), status("deno"), status("ffmpeg"), status("whisper-cli")];

const missing = { state: "missing", origin: null, path: null, version: null } as const;
export const freshMachine: ToolStatus[] = [
  status("yt-dlp", missing),
  status("deno", missing),
  status("ffmpeg", missing),
  status("whisper-cli", missing),
];

/** Required tools ready, optional ones missing. */
export const optionalMissing: ToolStatus[] = [
  status("yt-dlp"),
  status("deno", { origin: "system", path: "C:\\Program Files\\deno\\deno.exe" }),
  status("ffmpeg", missing),
  status("whisper-cli", missing),
];

/** A successful install of every tool, as the backend would stream it. */
export const installEvents: SetupEvent[] = (["yt-dlp", "deno", "ffmpeg", "whisper-cli"] as const).flatMap((tool) => [
  { event: "started", tool },
  { event: "progress", tool, downloaded: 1024 * 1024, total: 2 * 1024 * 1024 },
  { event: "progress", tool, downloaded: 2 * 1024 * 1024, total: 2 * 1024 * 1024 },
  { event: "installing", tool },
  { event: "done", tool, version: "1.0" },
]);
