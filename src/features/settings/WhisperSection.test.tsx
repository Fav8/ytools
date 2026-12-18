import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { WhisperSection } from "./WhisperSection";
import { backend, sendToChannel } from "@/test/ipc";
import { models, settings } from "@/test/fixtures";

afterEach(() => clearMocks());

describe("WhisperSection", () => {
  it("lists the models with size, status and the selected one", async () => {
    backend({});
    render(<WhisperSection />);
    await waitFor(() => expect(screen.getByTestId("model-small-select")).toBeChecked());
    expect(screen.getByTestId("model-small")).toHaveTextContent("Small (consigliato)465,0 MB");
    expect(screen.getByTestId("model-base-installed")).toHaveTextContent("scaricato");
    expect(screen.queryByTestId("model-small-installed")).not.toBeInTheDocument();
    expect(screen.getByTestId("model-large-v3-turbo")).toHaveTextContent("1549,3 MB");
  });

  it("changes the selected model", async () => {
    const user = userEvent.setup();
    const calls = backend({ set_whisper_model: (a) => ({ ...settings, whisperModel: a.model }) });
    render(<WhisperSection />);
    await user.click(await screen.findByTestId("model-base-select"));
    await waitFor(() => expect(screen.getByTestId("model-base-select")).toBeChecked());
    expect(calls).toEqual([{ cmd: "set_whisper_model", args: { model: "base" } }]);
  });

  it("downloads a model with progress", async () => {
    const user = userEvent.setup();
    let finish!: () => void;
    backend({
      download_model: (a) =>
        new Promise((resolve) => {
          sendToChannel(a.onProgress, [{ downloaded: 50, total: 200 }]);
          finish = () => resolve(models.map((m) => (m.id === "small" ? { ...m, installed: true } : m)));
        }),
    });
    render(<WhisperSection />);
    await user.click(await screen.findByTestId("model-small-download"));
    await waitFor(() =>
      expect(within(screen.getByTestId("model-small")).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25"),
    );
    // Only one download at a time.
    expect(screen.getByTestId("model-large-v3-turbo-download")).toBeDisabled();
    finish();
    expect(await screen.findByTestId("model-small-installed")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("deletes a model", async () => {
    const user = userEvent.setup();
    const calls = backend({ delete_model: () => models.map((m) => ({ ...m, installed: false })) });
    render(<WhisperSection />);
    await user.click(await screen.findByTestId("model-base-delete"));
    await waitFor(() => expect(screen.queryByTestId("model-base-installed")).not.toBeInTheDocument());
    expect(calls[0]).toEqual({ cmd: "delete_model", args: { model: "base" } });
  });

  it("shows download errors", async () => {
    const user = userEvent.setup();
    backend({
      download_model: () => {
        throw { code: "checksum_mismatch", message: "x", details: "expected a\nactual b" };
      },
    });
    render(<WhisperSection />);
    await user.click(await screen.findByTestId("model-small-download"));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "checksum_mismatch");
    expect(screen.getByTestId("model-small-download")).toBeEnabled();
  });
});
