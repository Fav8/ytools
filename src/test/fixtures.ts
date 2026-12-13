/** Sample backend data shared by component tests (Vitest) and UI E2E tests (Playwright). */
import type { Transcript, VideoInfo } from "@/lib/api";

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
