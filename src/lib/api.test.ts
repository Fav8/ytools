import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { api, formatTimestamp, safeFileName, timestampUrl, toAppError } from "./api";

afterEach(() => clearMocks());

describe("formatTimestamp", () => {
  it.each([
    [0, "00:00"],
    [65_000, "01:05"],
    [3_599_999, "59:59"],
    [3_725_000, "1:02:05"],
    [36_000_000, "10:00:00"],
  ])("%i ms -> %s", (ms, expected) => {
    expect(formatTimestamp(ms)).toBe(expected);
  });
});

describe("safeFileName", () => {
  it("removes characters Windows does not allow", () => {
    expect(safeFileName('RIVOLUZIONE: i "fatti" <importanti>?', "md")).toBe("RIVOLUZIONE i fatti importanti.md");
  });
  it("trims trailing dots and spaces and caps the length", () => {
    expect(safeFileName("Titolo...  ", "txt")).toBe("Titolo.txt");
    expect(safeFileName("a".repeat(300), "srt")).toHaveLength(124);
  });
  it("falls back when nothing is left", () => {
    expect(safeFileName("???", "vtt")).toBe("transcript.vtt");
  });
});

describe("timestampUrl", () => {
  it("rounds down to the second", () => {
    expect(timestampUrl("abc", 65_999)).toBe("https://www.youtube.com/watch?v=abc&t=65s");
  });
});

describe("invoke wrappers", () => {
  it("passes arguments with the names the Rust commands expect", async () => {
    const calls: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      calls.push([cmd, args]);
      return { id: "x" };
    });
    await api.getVideoInfo("https://youtu.be/x");
    expect(calls).toEqual([["get_video_info", { url: "https://youtu.be/x" }]]);
  });

  it("normalizes backend errors", async () => {
    mockIPC(() => {
      throw { code: "bot_check", message: "blocked", details: "ERROR: ..." };
    });
    await expect(api.getVideoInfo("u")).rejects.toEqual({ code: "bot_check", message: "blocked", details: "ERROR: ..." });
  });

  it("wraps unexpected errors as internal", () => {
    expect(toAppError("boom")).toEqual({ code: "internal", message: "boom", details: null });
  });
});
