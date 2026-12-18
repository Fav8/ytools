import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import App from "./App";
import { LANGUAGE_STORAGE_KEY } from "@/i18n";
import { backend, sendToChannel } from "@/test/ipc";
import { allReady, downloadedVideo, freshMachine, infoNoSubs, optionalMissing, transcriptWhisper, VIDEO_URL } from "@/test/fixtures";

afterEach(() => clearMocks());

const settingsHandlers = {};

describe("App boot", () => {
  it("shows a checking message, then the main screen when every tool is ready", async () => {
    backend({});
    render(<App />);
    expect(screen.getByTestId("boot-checking")).toBeInTheDocument();
    expect(await screen.findByTestId("page-transcript")).toBeInTheDocument();
    expect(screen.queryByTestId("setup-screen")).not.toBeInTheDocument();
  });

  it("opens the setup screen on a fresh machine", async () => {
    backend({ get_tool_statuses: () => freshMachine });
    render(<App />);
    expect(await screen.findByTestId("setup-screen")).toBeInTheDocument();
    expect(screen.queryByTestId("page-transcript")).not.toBeInTheDocument();
    // Nothing usable yet: no way to skip.
    expect(screen.queryByTestId("setup-skip")).not.toBeInTheDocument();
  });

  it("lets the user skip optional tools and reach the app", async () => {
    const user = userEvent.setup();
    backend({ get_tool_statuses: () => optionalMissing });
    render(<App />);
    await user.click(await screen.findByTestId("setup-skip"));
    expect(screen.getByTestId("page-transcript")).toBeInTheDocument();
  });

  it("shows an error if the tools cannot be checked", async () => {
    backend({
      get_tool_statuses: () => {
        throw { code: "internal", message: "boom", details: "stack" };
      },
    });
    render(<App />);
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "internal");
  });
});

describe("App shell", () => {
  it("opens on the Transcript section", async () => {
    backend({});
    render(<App />);
    await screen.findByTestId("page-transcript");
    expect(screen.getByTestId("nav-transcript")).toHaveAttribute("aria-current", "page");
  });

  it("navigates between sections from the sidebar", async () => {
    const user = userEvent.setup();
    backend(settingsHandlers);
    render(<App />);
    await screen.findByTestId("page-transcript");

    await user.click(screen.getByTestId("nav-download"));
    expect(screen.getByTestId("page-download")).toBeVisible();
    // Kept mounted (so a running job survives) but hidden.
    expect(screen.getByTestId("page-transcript")).not.toBeVisible();

    await user.click(screen.getByTestId("nav-settings"));
    expect(screen.getByTestId("page-settings")).toBeInTheDocument();
  });

  it("switches the UI language from Settings and persists the choice", async () => {
    const user = userEvent.setup();
    backend(settingsHandlers);
    render(<App />);
    await user.click(await screen.findByTestId("nav-settings"));
    expect(screen.getByRole("heading", { name: "Impostazioni" })).toBeInTheDocument();

    await user.selectOptions(screen.getByTestId("language-select"), "en");
    expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe("en");

    await user.selectOptions(screen.getByTestId("language-select"), "system");
    expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBeNull();
  });
});

// Keep the fixture import used even if a test above changes.
void allReady;

describe("App with a running transcription", () => {
  async function startHeldWhisper(user: ReturnType<typeof userEvent.setup>, extra: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
    let release!: () => void;
    const calls = backend(
      {
        get_video_info: () => infoNoSubs,
        transcribe_with_whisper: (args) =>
          new Promise((resolve) => {
            sendToChannel(args.onEvent, [
              { event: "stage", stage: "transcribing" },
              { event: "progress", stage: "transcribing", percent: 42 },
            ]);
            release = () => resolve(transcriptWhisper);
          }),
        ...extra,
      },
      { events: true },
    );
    render(<App />);
    await user.type(await screen.findByTestId("url-input"), VIDEO_URL);
    await user.click(screen.getByTestId("submit"));
    await user.click(await screen.findByTestId("whisper"));
    await screen.findByTestId("whisper-progress");
    return { calls, release: () => release() };
  }

  it("keeps running while browsing other sections, with a progress badge", async () => {
    const user = userEvent.setup();
    const { release } = await startHeldWhisper(user);
    expect(screen.getByTestId("badge-transcript")).toHaveTextContent("42%");

    await user.click(screen.getByTestId("nav-download"));
    expect(screen.getByTestId("badge-transcript")).toHaveTextContent("42%");

    release();
    await waitFor(() => expect(screen.queryByTestId("badge-transcript")).not.toBeInTheDocument());
    await user.click(screen.getByTestId("nav-transcript"));
    expect(screen.getByTestId("transcript-view")).toBeVisible();
  });

  it.each([
    [false, "stays open"],
    [true, "closes"],
  ])("asks before closing; answer %s -> window %s", async (answer) => {
    mockWindows("main");
    const user = userEvent.setup();
    // ask() with custom labels goes through the "message" command, which returns the clicked label.
    const { calls } = await startHeldWhisper(user, {
      "plugin:dialog|message": () => (answer ? "Esci" : "Resta"),
      "plugin:window|destroy": () => null,
    });
    await emit("tauri://close-requested");

    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    const ask = calls.find((c) => c.cmd === "plugin:dialog|message")!;
    expect(JSON.stringify(ask.args)).toContain("Una trascrizione è ancora in corso");
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:window|destroy")).toBe(answer));
  });

  it("closes without asking when nothing is running", async () => {
    mockWindows("main");
    const calls = backend({ "plugin:dialog|message": () => "Esci", "plugin:window|destroy": () => null }, { events: true });
    render(<App />);
    await screen.findByTestId("page-transcript");
    await emit("tauri://close-requested");
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:window|destroy")).toBe(true));
    expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(false);
  });

  it("mentions a running download too", async () => {
    mockWindows("main");
    const user = userEvent.setup();
    const { calls } = await startHeldWhisper(user, {
      start_download: () => new Promise((resolve) => setTimeout(() => resolve(downloadedVideo), 3000)),
      "plugin:dialog|message": () => "Resta",
    });
    await user.click(screen.getByTestId("nav-download"));
    await user.type(screen.getByTestId("download-url"), VIDEO_URL);
    await user.click(screen.getByTestId("download-submit"));
    expect(screen.getByTestId("badge-download")).toHaveTextContent("…");
    await emit("tauri://close-requested");
    await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|message")).toBe(true));
    const ask = calls.find((c) => c.cmd === "plugin:dialog|message")!;
    expect(JSON.stringify(ask.args)).toContain("Una trascrizione e un download sono ancora in corso");
  });
});
