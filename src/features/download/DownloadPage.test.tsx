import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { DownloadPage } from "./DownloadPage";
import { IDLE, reduce, useDownloadJob } from "./useDownloadJob";
import { backend, sendToChannel, type Handler } from "@/test/ipc";
import { DOWNLOAD_DIR, downloadedVideo, downloadEvents, settings, VIDEO_URL } from "@/test/fixtures";

afterEach(() => clearMocks());

function Page() {
  return <DownloadPage download={useDownloadJob()} />;
}

async function open(handlers: Record<string, Handler>) {
  const calls = backend(handlers);
  render(<Page />);
  await waitFor(() => expect(screen.getByTestId("download-folder")).toHaveTextContent(DOWNLOAD_DIR));
  return { calls, user: userEvent.setup() };
}

/** A download that stays running after streaming `events`, until resolved or rejected. */
function held(events: unknown[]) {
  const control: { resolve: () => void; reject: (e: unknown) => void } = { resolve: () => {}, reject: () => {} };
  const handler: Handler = (args) =>
    new Promise((resolve, reject) => {
      sendToChannel(args.onEvent, events);
      control.resolve = () => resolve(downloadedVideo);
      control.reject = reject;
    });
  return { control, handler };
}

describe("DownloadPage", () => {
  it("downloads a video, showing progress and then the file", async () => {
    const { control, handler } = held(downloadEvents.slice(0, 3));
    const { calls, user } = await open({ start_download: handler, "plugin:opener|reveal_item_in_dir": () => null });
    expect(screen.getByTestId("download-submit")).toBeDisabled();

    await user.type(screen.getByTestId("download-url"), `  ${VIDEO_URL} `);
    await user.click(screen.getByTestId("download-submit"));

    expect(await screen.findByText("Scarico… 42%")).toBeInTheDocument();
    expect(screen.getByTestId("download-speed")).toHaveTextContent("5,0 MB/s");
    expect(screen.getByTestId("video-title")).toHaveTextContent("RIVOLUZIONE FRANCESE");
    expect(screen.getByTestId("download-submit")).toBeDisabled();
    expect(screen.getByTestId("download-change-folder")).toBeDisabled();

    control.resolve();
    expect(await screen.findByTestId("download-done")).toHaveTextContent("50,0 MB");
    expect(screen.queryByTestId("download-progress")).not.toBeInTheDocument();
    expect(calls[0].args.request).toEqual({ url: VIDEO_URL, kind: "video", folder: DOWNLOAD_DIR });

    await user.click(screen.getByTestId("download-reveal"));
    expect(calls.at(-1)).toEqual({
      cmd: "plugin:opener|reveal_item_in_dir",
      args: { paths: [downloadedVideo.path] },
    });
  });

  it.each([
    ["video", "Unisco video e audio…"],
    ["audio", "Converto in MP3…"],
  ] as const)("%s: describes the final step", async (kind, text) => {
    const { handler } = held(downloadEvents);
    const { calls, user } = await open({ start_download: handler });
    await user.click(screen.getByTestId(`download-kind-${kind}`));
    await user.type(screen.getByTestId("download-url"), VIDEO_URL);
    await user.click(screen.getByTestId("download-submit"));
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(calls[0].args.request).toMatchObject({ kind });
  });

  it("cancels", async () => {
    const { control, handler } = held(downloadEvents.slice(0, 2));
    const { calls, user } = await open({
      start_download: handler,
      cancel_download: () => {
        control.reject({ code: "cancelled", message: "cancelled", details: null });
        return true;
      },
    });
    await user.type(screen.getByTestId("download-url"), VIDEO_URL);
    await user.click(screen.getByTestId("download-submit"));
    await user.click(await screen.findByTestId("download-cancel"));
    expect(await screen.findByTestId("download-cancelled")).toHaveTextContent("Download annullato.");
    expect(screen.queryByTestId("error-box")).not.toBeInTheDocument();
    expect(calls.map((c) => c.cmd)).toEqual(["start_download", "cancel_download"]);
    expect(screen.getByTestId("download-submit")).toBeEnabled();
  });

  it("explains errors", async () => {
    const { user } = await open({
      start_download: () => {
        throw { code: "private_video", message: "x", details: "ERROR: Private video" };
      },
    });
    await user.type(screen.getByTestId("download-url"), VIDEO_URL);
    await user.click(screen.getByTestId("download-submit"));
    expect(await screen.findByTestId("error-box")).toHaveTextContent("Questo video è privato.");
  });

  it("remembers the folder the user chooses", async () => {
    const { calls, user } = await open({
      "plugin:dialog|open": () => "D:\\Video",
      set_download_dir: (a) => ({ ...settings, downloadDir: a.path }),
    });
    await user.click(screen.getByTestId("download-change-folder"));
    await waitFor(() => expect(screen.getByTestId("download-folder")).toHaveTextContent("D:\\Video"));
    await waitFor(() => expect(calls).toHaveLength(2));
    expect(calls[0].args.options).toMatchObject({ directory: true, defaultPath: DOWNLOAD_DIR });
    expect(calls[1]).toEqual({ cmd: "set_download_dir", args: { path: "D:\\Video" } });
  });

  it("keeps the folder when the dialog is dismissed", async () => {
    const { calls, user } = await open({ "plugin:dialog|open": () => null });
    await user.click(screen.getByTestId("download-change-folder"));
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(screen.getByTestId("download-folder")).toHaveTextContent(DOWNLOAD_DIR);
  });

  it("asks for a folder when the system has no Downloads folder", async () => {
    backend({ get_download_dir: () => null });
    render(<Page />);
    await userEvent.setup().type(screen.getByTestId("download-url"), VIDEO_URL);
    expect(screen.getByTestId("download-folder")).toHaveTextContent("Scegli una cartella");
    expect(screen.getByTestId("download-submit")).toBeDisabled();
  });
});

describe("reduce", () => {
  it("builds the job state from the events", () => {
    const job = downloadEvents.reduce(reduce, { ...IDLE, running: true });
    expect(job).toMatchObject({ percent: 100, speed: null, processing: true });
    expect(job.info).toMatchObject({ channel: "Scuola Easy", durationSecs: 598 });
  });
});
