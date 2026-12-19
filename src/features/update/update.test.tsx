import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "@/App";
import { backend, sendToChannel } from "@/test/ipc";
import { freshMachine, infoAutoOnly, VIDEO_URL } from "@/test/fixtures";

afterEach(() => clearMocks());

const offline = () => {
  throw { code: "network", message: "offline", details: null };
};

describe("app update", () => {
  it("stays quiet when there is nothing new, or no connection", async () => {
    backend({ check_app_update: offline });
    render(<App />);
    await screen.findByTestId("page-transcript");
    expect(screen.queryByTestId("update-banner")).not.toBeInTheDocument();
    expect(screen.queryByTestId("error-box")).not.toBeInTheDocument();
  });

  it("offers the update, shows the progress and explains a failure", async () => {
    const user = userEvent.setup();
    let fail: (e: unknown) => void = () => {};
    const calls = backend({
      check_app_update: () => ({ version: "0.2.0" }),
      install_app_update: () => new Promise((_, reject) => (fail = reject)),
    });
    render(<App />);
    const banner = await screen.findByTestId("update-banner");
    expect(banner).toHaveTextContent("0.2.0");

    await user.click(screen.getByTestId("update-install"));
    const install = calls.find((c) => c.cmd === "install_app_update")!;
    act(() => sendToChannel(install.args.onProgress, [{ downloaded: 50, total: 200 }]));
    await waitFor(() => expect(banner).toHaveTextContent("25%"));
    expect(screen.queryByTestId("update-install")).not.toBeInTheDocument();

    act(() => fail({ code: "checksum_mismatch", message: "bad signature", details: null }));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "checksum_mismatch");
    expect(screen.getByTestId("update-install")).toBeEnabled();
  });

  it("can be postponed", async () => {
    const user = userEvent.setup();
    backend({ check_app_update: () => ({ version: "0.2.0" }) });
    render(<App />);
    await user.click(await screen.findByTestId("update-later"));
    expect(screen.queryByTestId("update-banner")).not.toBeInTheDocument();
  });

  it("is offered on the setup screen too", async () => {
    backend({ get_tool_statuses: () => freshMachine, check_app_update: () => ({ version: "0.2.0" }) });
    render(<App />);
    expect(await screen.findByTestId("setup-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("update-banner")).toBeInTheDocument();
  });

  it("cannot interrupt a running download", async () => {
    const user = userEvent.setup();
    backend({
      check_app_update: () => ({ version: "0.2.0" }),
      get_video_info: () => infoAutoOnly,
      start_download: () => new Promise(() => {}),
    });
    render(<App />);
    await user.click(await screen.findByTestId("nav-download"));
    expect(await screen.findByTestId("update-install")).toBeEnabled();
    const page = screen.getByTestId("page-download");
    await user.type(page.querySelector("input:not([type=radio])")!, VIDEO_URL + "{Enter}");
    await waitFor(() => expect(screen.getByTestId("update-install")).toBeDisabled());
  });

  it("can be checked from the settings, reporting the result", async () => {
    const user = userEvent.setup();
    const replies = [() => null, () => null, offline, () => ({ version: "0.2.0" })];
    let i = 0;
    backend({ check_app_update: () => replies[i++]() });
    render(<App />);
    await user.click(await screen.findByTestId("nav-settings"));
    expect(await screen.findByTestId("app-version")).toHaveTextContent("0.1.0");

    await user.click(screen.getByTestId("update-check"));
    expect(await screen.findByTestId("update-none")).toBeInTheDocument();
    await user.click(screen.getByTestId("update-check"));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "network");
    await user.click(screen.getByTestId("update-check"));
    expect(await screen.findByTestId("update-banner")).toBeInTheDocument();
    expect(screen.queryByTestId("error-box")).not.toBeInTheDocument();
  });
});
