import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";
import { LANGUAGE_STORAGE_KEY } from "@/i18n";

describe("App shell", () => {
  it("opens on the Transcript section", () => {
    render(<App />);
    expect(screen.getByTestId("page-transcript")).toBeInTheDocument();
    expect(screen.getByTestId("nav-transcript")).toHaveAttribute("aria-current", "page");
  });

  it("navigates between sections from the sidebar", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByTestId("nav-download"));
    expect(screen.getByTestId("page-download")).toBeInTheDocument();
    expect(screen.queryByTestId("page-transcript")).not.toBeInTheDocument();

    await user.click(screen.getByTestId("nav-settings"));
    expect(screen.getByTestId("page-settings")).toBeInTheDocument();
  });

  it("switches the UI language from Settings and persists the choice", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByTestId("nav-settings"));
    expect(screen.getByRole("heading", { name: "Impostazioni" })).toBeInTheDocument();

    await user.selectOptions(screen.getByTestId("language-select"), "en");
    expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe("en");

    await user.selectOptions(screen.getByTestId("language-select"), "system");
    expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBeNull();
  });
});
