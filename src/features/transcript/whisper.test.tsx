import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { TranscriptPage } from "./TranscriptPage";
import { estimateRemaining, IDLE, reduce, useWhisperJob, type WhisperJob } from "./useWhisperJob";
import { formatDuration } from "./WhisperProgress";
import { backend, sendToChannel } from "@/test/ipc";
import { infoAutoOnly, infoNoSubs, transcriptIt, transcriptWhisper, VIDEO_URL, whisperEvents } from "@/test/fixtures";
import type { WhisperEvent } from "@/lib/api";

afterEach(() => clearMocks());

function Page() {
  const whisper = useWhisperJob();
  return <TranscriptPage whisper={whisper} />;
}

describe("whisper job state", () => {
  it("follows stages, progress, segments and language", () => {
    let job: WhisperJob = { ...IDLE, running: true };
    job = whisperEvents.reduce((j, e, i) => reduce(j, e, 1000 + i), job);
    expect(job.stage).toBe("transcribing");
    expect(job.percent).toBe(100);
    expect(job.segments).toHaveLength(2);
    expect(job.language).toBe("it");
  });

  it("resets progress when a new stage starts and ignores stale progress", () => {
    let job = reduce({ ...IDLE, running: true }, { event: "stage", stage: "downloadingAudio" }, 0);
    job = reduce(job, { event: "progress", stage: "downloadingAudio", percent: 70 }, 1);
    job = reduce(job, { event: "stage", stage: "converting" }, 2);
    expect(job.percent).toBeNull();
    job = reduce(job, { event: "progress", stage: "downloadingAudio", percent: 90 }, 3);
    expect(job.percent).toBeNull();
  });

  it("starts over on GPU fallback", () => {
    let job = reduce({ ...IDLE, running: true }, { event: "stage", stage: "transcribing" }, 0);
    job = reduce(job, { event: "segment", segment: { startMs: 0, endMs: 1, text: "x" } }, 1);
    job = reduce(job, { event: "gpuFallback" }, 5000);
    expect(job).toMatchObject({ gpuFallback: true, segments: [], percent: null, stageStartedAt: 5000 });
  });

  it("estimates the remaining time from the stage's own progress", () => {
    const job: WhisperJob = { ...IDLE, running: true, stage: "transcribing", stageStartedAt: 0, percent: 25 };
    expect(estimateRemaining(job, 60_000)).toBe(180_000); // 25% in 1 min -> 3 min left
    expect(estimateRemaining({ ...job, percent: 2 }, 60_000)).toBeNull(); // too early
    expect(estimateRemaining({ ...job, percent: 100 }, 60_000)).toBeNull();
    expect(estimateRemaining({ ...job, running: false }, 60_000)).toBeNull();
  });

  it.each([
    [500, "1 s"],
    [45_000, "45 s"],
    [180_000, "3 min"],
    [4_000_000, "1 h 7 min"],
  ])("formats %i ms as %s", (ms, text) => {
    expect(formatDuration(ms)).toBe(text);
  });
});

/** Backend where Whisper streams `events`, waits for `release()` if given, then returns. */
function whisperBackend(opts: { events?: WhisperEvent[]; hold?: boolean; result?: unknown; error?: unknown; info?: unknown } = {}) {
  let release: () => void = () => {};
  const calls = backend({
    get_video_info: () => opts.info ?? infoNoSubs,
    get_youtube_transcript: () => transcriptIt,
    cancel_whisper: () => {
      release();
      return true;
    },
    transcribe_with_whisper: (args) =>
      new Promise((resolve, reject) => {
        sendToChannel(args.onEvent, opts.events ?? whisperEvents);
        const finish = () => (opts.error ? reject(opts.error) : resolve(opts.result ?? transcriptWhisper));
        if (opts.hold) release = finish;
        else finish();
      }),
  });
  return { calls, release: () => release() };
}

async function load(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByTestId("url-input"), VIDEO_URL);
  await user.click(screen.getByTestId("submit"));
  await screen.findByTestId("whisper-controls");
}

describe("TranscriptPage with Whisper", () => {
  it("offers Whisper as the main action when there are no subtitles", async () => {
    const user = userEvent.setup();
    whisperBackend();
    render(<Page />);
    await load(user);
    expect(screen.getByTestId("whisper")).toHaveTextContent("Trascrivi con Whisper");
    expect(screen.getByTestId("whisper")).toBeEnabled();
    // The small model is not downloaded yet: the user is told before starting.
    expect(screen.getByTestId("whisper-model-info")).toHaveTextContent("Modello: small · il modello small (465,0 MB) verrà scaricato la prima volta");
    // Spoken language defaults to the video's language.
    expect(screen.getByTestId("whisper-language")).toHaveValue("it");
  });

  it("offers re-transcription when subtitles exist", async () => {
    const user = userEvent.setup();
    whisperBackend({ info: infoAutoOnly });
    render(<Page />);
    await load(user);
    await screen.findByTestId("transcript-view");
    expect(screen.getByTestId("whisper")).toHaveTextContent("Ritrascrivi con Whisper");
  });

  it("shows live progress with preview, then the final transcript", async () => {
    const user = userEvent.setup();
    const { calls, release } = whisperBackend({ hold: true });
    render(<Page />);
    await load(user);
    await user.selectOptions(screen.getByTestId("whisper-language"), "auto");
    await user.click(screen.getByTestId("whisper"));

    const panel = await screen.findByTestId("whisper-progress");
    expect(within(panel).getByTestId("whisper-stage")).toHaveTextContent("Trascrivo… 100%");
    expect(within(panel).getAllByTestId("whisper-segment")).toHaveLength(2);
    expect(screen.getByTestId("whisper")).toBeDisabled();
    expect(screen.getByTestId("submit")).toBeDisabled();
    expect(calls.find((c) => c.cmd === "transcribe_with_whisper")?.args.request).toEqual({
      url: infoNoSubs.url,
      model: null,
      language: null,
    });

    release();
    await screen.findByTestId("transcript-view");
    expect(screen.queryByTestId("whisper-progress")).not.toBeInTheDocument();
    expect(screen.getByTestId("transcript-source")).toHaveTextContent("Whisper in locale (small)");
    expect(screen.getAllByTestId("paragraph")).toHaveLength(2);
  });

  it("passes the chosen language", async () => {
    const user = userEvent.setup();
    const { calls } = whisperBackend();
    render(<Page />);
    await load(user);
    await user.selectOptions(screen.getByTestId("whisper-language"), "en");
    await user.click(screen.getByTestId("whisper"));
    await screen.findByTestId("transcript-view");
    expect((calls.find((c) => c.cmd === "transcribe_with_whisper")?.args.request as { language: string }).language).toBe("en");
  });

  it("can be cancelled", async () => {
    const user = userEvent.setup();
    const { calls } = whisperBackend({ hold: true, error: { code: "cancelled", message: "cancelled", details: null } });
    render(<Page />);
    await load(user);
    await user.click(screen.getByTestId("whisper"));
    await user.click(await screen.findByTestId("whisper-cancel"));

    expect(await screen.findByTestId("whisper-cancelled")).toHaveTextContent("Trascrizione annullata.");
    expect(calls.some((c) => c.cmd === "cancel_whisper")).toBe(true);
    expect(screen.queryByTestId("error-box")).not.toBeInTheDocument();
    expect(screen.getByTestId("whisper")).toBeEnabled();
  });

  it("shows errors", async () => {
    const user = userEvent.setup();
    whisperBackend({ error: { code: "busy", message: "x", details: null } });
    render(<Page />);
    await load(user);
    await user.click(screen.getByTestId("whisper"));
    expect(await screen.findByTestId("error-box")).toHaveTextContent("C’è già un’operazione di questo tipo in corso");
  });

  it("tells the user when the GPU was not usable", async () => {
    const user = userEvent.setup();
    whisperBackend({ hold: true, events: [{ event: "stage", stage: "transcribing" }, { event: "gpuFallback" }] });
    render(<Page />);
    await load(user);
    await user.click(screen.getByTestId("whisper"));
    expect(await screen.findByTestId("whisper-gpu-fallback")).toHaveTextContent("continuo con il processore");
    expect(screen.getByTestId("whisper-eta")).toHaveTextContent("stimo il tempo rimanente");
  });

  /** Tauri injects `window.Notification`; record what would be shown. */
  function stubNotifications() {
    const shown: { title: string; body?: string }[] = [];
    class FakeNotification {
      static permission = "granted";
      constructor(title: string, options?: { body?: string }) {
        shown.push({ title, body: options?.body });
      }
    }
    vi.stubGlobal("Notification", FakeNotification);
    return shown;
  }

  it("notifies when the window is in the background", async () => {
    const user = userEvent.setup();
    whisperBackend();
    const shown = stubNotifications();
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    render(<Page />);
    await load(user);
    await user.click(screen.getByTestId("whisper"));
    await waitFor(() => expect(shown).toEqual([{ title: "Trascrizione completata", body: infoNoSubs.title }]));
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("does not notify when the user is looking at the app", async () => {
    const user = userEvent.setup();
    whisperBackend();
    const shown = stubNotifications();
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    render(<Page />);
    await load(user);
    await user.click(screen.getByTestId("whisper"));
    await screen.findByTestId("transcript-view");
    expect(shown).toEqual([]);
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });
});
