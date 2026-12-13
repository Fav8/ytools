import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import App from "./App";
import { LANGUAGE_STORAGE_KEY } from "@/i18n";
import { backend } from "@/test/ipc";
import { allReady, freshMachine, optionalMissing } from "@/test/fixtures";

afterEach(() => clearMocks());

/** Settings page loads tools and settings: give it something. */
const settingsHandlers = {
  get_settings: () => ({ allowSystemTools: true, lastYtdlpCheck: null }),
};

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
    expect(screen.getByTestId("page-download")).toBeInTheDocument();
    expect(screen.queryByTestId("page-transcript")).not.toBeInTheDocument();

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
