import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import { TranscriptPage } from "./TranscriptPage";
import { infoAutoOnly, infoNoSubs, transcriptEn, transcriptIt, VIDEO_URL } from "@/test/fixtures";
import itCatalog from "@/i18n/locales/it.json";
import enCatalog from "@/i18n/locales/en.json";
import type { ErrorCode } from "@/lib/api";

type Handler = (args: Record<string, unknown>) => unknown;

/** Installs a fake backend and records every call. */
function backend(handlers: Record<string, Handler>) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd: string, args?: InvokeArgs) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    const h = handlers[cmd];
    if (!h) throw new Error(`unexpected command ${cmd}`);
    return h(a);
  });
  return calls;
}

const happyPath = {
  get_video_info: () => infoAutoOnly,
  get_youtube_transcript: (a: Record<string, unknown>) =>
    (a.track as { key: string }).key === "it-orig" ? transcriptIt : transcriptEn,
};

async function submitUrl(user: ReturnType<typeof userEvent.setup>, url = VIDEO_URL) {
  await user.type(screen.getByTestId("url-input"), url);
  await user.click(screen.getByTestId("submit"));
}

afterEach(() => clearMocks());

describe("TranscriptPage", () => {
  it("disables the button until a link is typed", async () => {
    const user = userEvent.setup();
    render(<TranscriptPage />);
    expect(screen.getByTestId("submit")).toBeDisabled();
    await user.type(screen.getByTestId("url-input"), "   ");
    expect(screen.getByTestId("submit")).toBeDisabled();
  });

  it("fetches info, picks the default track and shows the transcript", async () => {
    const user = userEvent.setup();
    const calls = backend(happyPath);
    render(<TranscriptPage />);
    await submitUrl(user, `  ${VIDEO_URL}  `);

    expect(await screen.findByTestId("transcript-view")).toBeInTheDocument();
    expect(screen.getByTestId("video-title")).toHaveTextContent("RIVOLUZIONE FRANCESE");
    expect(screen.getByTestId("video-card")).toHaveTextContent("Scuola Easy · 09:58");
    expect(screen.getByTestId("transcript-source")).toHaveTextContent("Sottotitoli automatici di YouTube");
    expect(screen.getAllByTestId("paragraph")).toHaveLength(2);
    expect(screen.getByTestId("transcript-stats")).toHaveTextContent("2 paragrafi · 12 parole");
    expect(screen.getByTestId("track-select")).toHaveValue("1");

    expect(calls.map((c) => c.cmd)).toEqual(["get_video_info", "get_youtube_transcript"]);
    expect(calls[0].args).toEqual({ url: VIDEO_URL });
    expect(calls[1].args).toEqual({ url: infoAutoOnly.url, track: infoAutoOnly.tracks[1] });
  });

  it("shows a loading message while working", async () => {
    const user = userEvent.setup();
    let release!: () => void;
    backend({
      get_video_info: () => new Promise((r) => (release = () => r(infoAutoOnly))),
      get_youtube_transcript: () => transcriptIt,
    });
    render(<TranscriptPage />);
    await submitUrl(user);
    expect(screen.getByTestId("loading")).toHaveTextContent("Leggo le informazioni del video");
    expect(screen.getByTestId("submit")).toBeDisabled();
    release();
    await screen.findByTestId("transcript-view");
    expect(screen.queryByTestId("loading")).not.toBeInTheDocument();
  });

  it("reloads the transcript when another track is chosen", async () => {
    const user = userEvent.setup();
    const calls = backend(happyPath);
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");

    await user.selectOptions(screen.getByTestId("track-select"), "0");
    await waitFor(() => expect(screen.getAllByTestId("paragraph")[0]).toHaveTextContent("The important facts."));
    expect(calls.at(-1)?.args.track).toEqual(infoAutoOnly.tracks[0]);
  });

  it("explains when a video has no subtitles", async () => {
    const user = userEvent.setup();
    const calls = backend({ get_video_info: () => infoNoSubs });
    render(<TranscriptPage />);
    await submitUrl(user);
    expect(await screen.findByTestId("no-subtitles")).toBeInTheDocument();
    expect(screen.queryByTestId("track-select")).not.toBeInTheDocument();
    expect(calls.map((c) => c.cmd)).toEqual(["get_video_info"]);
  });

  it("shows translated backend errors with expandable details", async () => {
    const user = userEvent.setup();
    backend({
      get_video_info: () => {
        throw { code: "bot_check", message: "yt-dlp failed", details: "ERROR: Sign in to confirm you’re not a bot" };
      },
    });
    render(<TranscriptPage />);
    await submitUrl(user);
    const box = await screen.findByTestId("error-box");
    expect(box).toHaveAttribute("data-error-code", "bot_check");
    expect(box).toHaveTextContent("YouTube ha chiesto di confermare che non sei un bot");
    expect(within(box).getByText("Dettagli")).toBeInTheDocument();
    expect(box).toHaveTextContent("Sign in to confirm");
  });

  it("clears a previous error on a new attempt", async () => {
    const user = userEvent.setup();
    let fail = true;
    backend({
      get_video_info: () => {
        if (fail) throw { code: "network", message: "x", details: null };
        return infoAutoOnly;
      },
      get_youtube_transcript: () => transcriptIt,
    });
    render(<TranscriptPage />);
    await submitUrl(user);
    expect(await screen.findByTestId("error-box")).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByTestId("submit"));
    await screen.findByTestId("transcript-view");
    expect(screen.queryByTestId("error-box")).not.toBeInTheDocument();
  });

  it("toggles timestamps and opens YouTube at the right second", async () => {
    const user = userEvent.setup();
    const calls = backend({ ...happyPath, "plugin:opener|open_url": () => null });
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");

    const stamps = screen.getAllByTestId("timestamp");
    expect(stamps.map((s) => s.textContent)).toEqual(["[00:00]", "[01:05]"]);
    await user.click(stamps[1]);
    expect(calls.at(-1)).toMatchObject({
      cmd: "plugin:opener|open_url",
      args: { url: "https://www.youtube.com/watch?v=YtnTx5MqlRM&t=65s" },
    });

    await user.click(screen.getByTestId("toggle-timestamps"));
    expect(screen.queryAllByTestId("timestamp")).toHaveLength(0);
  });

  it("copies the whole text, honoring the timestamp toggle", async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    const calls = backend({ ...happyPath, render_transcript: () => "rendered text" });
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");

    await user.click(screen.getByTestId("toggle-timestamps"));
    await user.click(screen.getByTestId("copy-all"));

    expect(await screen.findByTestId("notice")).toHaveTextContent("Copiato!");
    expect(writeText).toHaveBeenCalledWith("rendered text");
    expect(calls.at(-1)).toMatchObject({
      cmd: "render_transcript",
      args: {
        format: "txt",
        options: { timestamps: false, header: false },
        meta: { title: infoAutoOnly.title, url: infoAutoOnly.url, videoId: infoAutoOnly.id },
      },
    });
  });

  it.each(["txt", "md", "srt", "vtt"] as const)("exports .%s through the save dialog", async (format) => {
    const user = userEvent.setup();
    const calls = backend({
      ...happyPath,
      "plugin:dialog|save": () => `C:\\Users\\me\\Desktop\\out.${format}`,
      export_transcript: () => null,
    });
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");
    await user.click(screen.getByTestId(`export-${format}`));

    expect(await screen.findByTestId("notice")).toHaveTextContent(`Salvato in C:\\Users\\me\\Desktop\\out.${format}`);
    const dialog = calls.find((c) => c.cmd === "plugin:dialog|save")!;
    expect(dialog.args.options).toMatchObject({
      defaultPath: `RIVOLUZIONE FRANCESE i Fatti Importanti da Sapere (Riassunto).${format}`,
      filters: [{ extensions: [format] }],
    });
    expect(calls.at(-1)).toMatchObject({
      cmd: "export_transcript",
      args: { path: `C:\\Users\\me\\Desktop\\out.${format}`, format, options: { timestamps: true, header: true } },
    });
  });

  it("does nothing when the save dialog is cancelled", async () => {
    const user = userEvent.setup();
    const calls = backend({ ...happyPath, "plugin:dialog|save": () => null });
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");
    await user.click(screen.getByTestId("export-md"));
    await waitFor(() => expect(calls.at(-1)?.cmd).toBe("plugin:dialog|save"));
    expect(calls.some((c) => c.cmd === "export_transcript")).toBe(false);
    expect(screen.queryByTestId("notice")).not.toBeInTheDocument();
  });

  it("shows export errors", async () => {
    const user = userEvent.setup();
    backend({
      ...happyPath,
      "plugin:dialog|save": () => "Z:\\nope.txt",
      export_transcript: () => {
        throw { code: "io", message: "denied", details: "Access is denied" };
      },
    });
    render(<TranscriptPage />);
    await submitUrl(user);
    await screen.findByTestId("transcript-view");
    await user.click(screen.getByTestId("export-txt"));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "io");
  });
});

describe("error messages", () => {
  const codes: ErrorCode[] = [
    "invalid_url", "login_required", "age_restricted", "private_video", "geo_blocked", "bot_check",
    "unavailable", "network", "no_subtitles", "tool_missing", "tool_failed", "cancelled", "io", "internal",
  ];
  it.each(codes)("%s is translated in Italian and English", (code) => {
    expect((itCatalog.errors as Record<string, string>)[code]).toBeTruthy();
    expect((enCatalog.errors as Record<string, string>)[code]).toBeTruthy();
  });
});
