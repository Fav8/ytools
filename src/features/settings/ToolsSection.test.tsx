import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { ToolsSection } from "./ToolsSection";
import { backend, sendToChannel } from "@/test/ipc";
import { allReady, optionalMissing } from "@/test/fixtures";

afterEach(() => clearMocks());

const settings = { allowSystemTools: true, lastYtdlpCheck: null };

describe("ToolsSection", () => {
  it("shows every tool with version, path and origin", async () => {
    backend({ get_tool_statuses: () => optionalMissing, get_settings: () => settings });
    render(<ToolsSection />);
    expect(await screen.findByTestId("tool-yt-dlp-state")).toHaveTextContent("Pronto · 2026.12.12");
    expect(screen.getByTestId("tool-deno-path")).toHaveTextContent("C:\\Program Files\\deno\\deno.exe (di sistema)");
    expect(screen.getByTestId("tool-yt-dlp-path")).toHaveTextContent("(di ytools)");
    expect(screen.getByTestId("allow-system-tools")).toBeChecked();
  });

  it("toggling system tools saves the setting and re-checks the tools", async () => {
    const user = userEvent.setup();
    const calls = backend({
      get_tool_statuses: () => allReady,
      get_settings: () => settings,
      set_allow_system_tools: (a) => ({ ...settings, allowSystemTools: a.allow }),
    });
    render(<ToolsSection />);
    await user.click(await screen.findByTestId("allow-system-tools"));
    await waitFor(() => expect(screen.getByTestId("allow-system-tools")).not.toBeChecked());
    const cmds = calls.map((c) => c.cmd);
    expect(cmds).toContain("set_allow_system_tools");
    expect(calls.find((c) => c.cmd === "set_allow_system_tools")?.args).toEqual({ allow: false });
    expect(cmds.lastIndexOf("get_tool_statuses")).toBeGreaterThan(cmds.indexOf("set_allow_system_tools"));
  });

  it.each([
    [true, "yt-dlp aggiornato alla versione 2027.01.05."],
    [false, "yt-dlp è già aggiornato (2027.01.05)."],
  ])("updates yt-dlp on demand (updated=%s)", async (updated, message) => {
    const user = userEvent.setup();
    backend({
      get_tool_statuses: () => allReady,
      get_settings: () => settings,
      update_ytdlp: () => ({ updated, version: "2027.01.05" }),
    });
    render(<ToolsSection />);
    await user.click(await screen.findByTestId("update-ytdlp"));
    expect(await screen.findByTestId("tools-notice")).toHaveTextContent(message);
  });

  it("shows update errors", async () => {
    const user = userEvent.setup();
    backend({
      get_tool_statuses: () => allReady,
      get_settings: () => settings,
      update_ytdlp: () => {
        throw { code: "network", message: "x", details: "dns" };
      },
    });
    render(<ToolsSection />);
    await user.click(await screen.findByTestId("update-ytdlp"));
    expect(await screen.findByTestId("error-box")).toHaveAttribute("data-error-code", "network");
    expect(screen.queryByTestId("tools-notice")).not.toBeInTheDocument();
  });

  it("installs missing tools from Settings", async () => {
    const user = userEvent.setup();
    const calls = backend({
      get_tool_statuses: () => optionalMissing,
      get_settings: () => settings,
      install_tools: (a) => {
        sendToChannel(a.onEvent, [{ event: "done", tool: "ffmpeg", version: "n8.1" }]);
        return allReady;
      },
    });
    render(<ToolsSection />);
    await user.click(await screen.findByTestId("tools-install-missing"));
    await waitFor(() => expect(screen.queryByTestId("tools-install-missing")).not.toBeInTheDocument());
    expect(calls.find((c) => c.cmd === "install_tools")?.args.tools).toEqual(["ffmpeg", "whisper-cli"]);
    expect(screen.getByTestId("tool-ffmpeg-state")).toHaveTextContent("Pronto");
  });

  it("hides the install button when nothing is missing", async () => {
    backend({ get_tool_statuses: () => allReady, get_settings: () => settings });
    render(<ToolsSection />);
    await screen.findByTestId("tool-yt-dlp-state");
    expect(screen.queryByTestId("tools-install-missing")).not.toBeInTheDocument();
  });
});
