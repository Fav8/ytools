import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { SetupScreen } from "./SetupScreen";
import { applyEvent } from "./useInstaller";
import { backend, sendToChannel } from "@/test/ipc";
import { allReady, freshMachine, installEvents, optionalMissing } from "@/test/fixtures";
import type { SetupEvent, ToolStatus } from "@/lib/api";

afterEach(() => clearMocks());

describe("applyEvent", () => {
  it("tracks each tool through its phases", () => {
    let p = applyEvent({}, { event: "started", tool: "deno" });
    expect(p.deno).toEqual({ phase: "downloading", downloaded: 0, total: null });
    p = applyEvent(p, { event: "progress", tool: "deno", downloaded: 10, total: 20 });
    expect(p.deno).toEqual({ phase: "downloading", downloaded: 10, total: 20 });
    p = applyEvent(p, { event: "installing", tool: "deno" });
    p = applyEvent(p, { event: "done", tool: "deno", version: "2.9.9" });
    expect(p.deno).toEqual({ phase: "done", version: "2.9.9" });
    const err = { code: "network" as const, message: "x", details: null };
    p = applyEvent(p, { event: "failed", tool: "ffmpeg", error: err });
    expect(p.ffmpeg).toEqual({ phase: "failed", error: err });
    expect(p.deno).toEqual({ phase: "done", version: "2.9.9" });
  });
});

describe("SetupScreen", () => {
  it("lists every tool as to-install on a fresh machine", () => {
    render(<SetupScreen initial={freshMachine} onDone={() => {}} />);
    for (const tool of ["yt-dlp", "deno", "ffmpeg", "whisper-cli"]) {
      expect(screen.getByTestId(`tool-${tool}-state`)).toHaveTextContent("Da installare");
    }
    expect(screen.getByTestId("tool-yt-dlp")).toHaveTextContent("obbligatorio");
    expect(screen.getByTestId("tool-ffmpeg")).toHaveTextContent("per Whisper e download");
  });

  it("installs with live progress and then lets the user in", async () => {
    const user = userEvent.setup();
    const onDone = vi.fn();
    let release!: () => void;
    const calls = backend({
      install_tools: (args) =>
        new Promise<ToolStatus[]>((resolve) => {
          // Stream the first part, then pause so the test can look at the progress.
          sendToChannel(args.onEvent, installEvents.slice(0, 2));
          release = () => {
            sendToChannel(args.onEvent, installEvents);
            resolve(allReady);
          };
        }),
    });
    render(<SetupScreen initial={freshMachine} onDone={onDone} />);
    await user.click(screen.getByTestId("setup-install"));

    expect(calls.at(-1)?.args.tools).toEqual(["yt-dlp", "deno", "ffmpeg", "whisper-cli"]);
    await waitFor(() => expect(screen.getByTestId("tool-yt-dlp-state")).toHaveTextContent("Scarico… 1,0 MB / 2,0 MB"));
    expect(within(screen.getByTestId("tool-yt-dlp")).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByTestId("setup-install")).toBeDisabled();

    release();
    expect(await screen.findByTestId("setup-done")).toHaveTextContent("Tutto pronto!");
    expect(screen.getByTestId("tool-deno-state")).toHaveTextContent("Pronto · 1.0");
    await user.click(screen.getByTestId("setup-continue"));
    expect(onDone).toHaveBeenCalledWith(allReady);
  });

  it("explains failures, shows details and offers a retry", async () => {
    const user = userEvent.setup();
    const failed: SetupEvent = {
      event: "failed",
      tool: "deno",
      error: { code: "checksum_mismatch", message: "x", details: "expected aaa\nactual bbb" },
    };
    let attempt = 0;
    const stillMissing = freshMachine.map((s) => (s.tool === "deno" ? s : { ...s, state: "ready" as const }));
    backend({
      install_tools: (args) => {
        attempt++;
        if (attempt === 1) {
          sendToChannel(args.onEvent, [{ event: "started", tool: "deno" }, failed]);
          return stillMissing;
        }
        sendToChannel(args.onEvent, [{ event: "done", tool: "deno", version: "2.9.9" }]);
        return allReady;
      },
    });
    render(<SetupScreen initial={freshMachine} onDone={() => {}} />);
    await user.click(screen.getByTestId("setup-install"));

    expect(await screen.findByTestId("setup-failed")).toHaveTextContent("Senza gli strumenti obbligatori");
    const deno = screen.getByTestId("tool-deno");
    expect(deno).toHaveAttribute("data-tone", "bad");
    expect(deno).toHaveTextContent("non corrisponde a quello ufficiale");
    expect(deno).toHaveTextContent("expected aaa");
    // Required tool missing: no skipping.
    expect(screen.queryByTestId("setup-skip")).not.toBeInTheDocument();
    expect(screen.getByTestId("setup-install")).toHaveTextContent("Riprova");

    await user.click(screen.getByTestId("setup-install"));
    expect(await screen.findByTestId("setup-done")).toBeInTheDocument();
  });

  it("allows skipping when only optional tools failed", async () => {
    const user = userEvent.setup();
    const onDone = vi.fn();
    backend({
      install_tools: (args) => {
        sendToChannel(args.onEvent, [
          { event: "failed", tool: "ffmpeg", error: { code: "network", message: "x", details: null } },
          { event: "done", tool: "whisper-cli", version: "b5907" },
        ]);
        return optionalMissing.map((s) => (s.tool === "whisper-cli" ? { ...s, state: "ready" as const } : s));
      },
    });
    render(<SetupScreen initial={optionalMissing} onDone={onDone} />);
    await user.click(screen.getByTestId("setup-install"));
    expect(await screen.findByTestId("setup-failed")).toHaveTextContent("Alcuni strumenti non sono stati installati.");
    await user.click(screen.getByTestId("setup-skip"));
    expect(onDone).toHaveBeenCalled();
  });

  it("shows tools found on the system", () => {
    render(<SetupScreen initial={optionalMissing} onDone={() => {}} />);
    expect(screen.getByTestId("tool-deno-state")).toHaveTextContent("Trovato nel sistema · 2.9.9");
  });

  it("marks tools that cannot be installed on this platform", () => {
    const mac = optionalMissing.map((s) =>
      s.tool === "whisper-cli" ? { ...s, state: "unavailable" as const, installable: false } : s,
    );
    render(<SetupScreen initial={mac} onDone={() => {}} />);
    expect(screen.getByTestId("tool-whisper-cli-state")).toHaveTextContent("Non disponibile su questo sistema");
  });

  it("reports a backend crash during install", async () => {
    const user = userEvent.setup();
    backend({
      install_tools: () => {
        throw { code: "internal", message: "panic", details: null };
      },
    });
    render(<SetupScreen initial={freshMachine} onDone={() => {}} />);
    await user.click(screen.getByTestId("setup-install"));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "internal");
    expect(screen.getByTestId("setup-install")).toBeEnabled();
  });
});
