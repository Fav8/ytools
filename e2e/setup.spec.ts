import { expect, test } from "@playwright/test";
import { installTauriMock, recordedCalls } from "./mock-tauri";
import { allReady, freshMachine, installEvents, optionalMissing } from "../src/test/fixtures";

test.describe("first-run setup", () => {
  test("fresh machine: install everything with progress, then use the app", async ({ page }) => {
    await installTauriMock(page, {
      get_tool_statuses: { result: freshMachine },
      // Pause after yt-dlp reached 50% so the test can see the progress deterministically.
      install_tools: {
        stream: { arg: "onEvent", messages: installEvents, intervalMs: 20, holdAfter: { index: 1, ms: 3000 } },
        result: allReady,
      },
    });
    await page.goto("/");

    await expect(page.getByTestId("setup-screen")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Configurazione iniziale" })).toBeVisible();
    await expect(page.getByTestId("setup-skip")).toHaveCount(0);

    await page.getByTestId("setup-install").click();
    // Progress is visible while downloading.
    await expect(page.getByTestId("tool-yt-dlp-state")).toHaveText("Scarico… 1,0 MB / 2,0 MB");
    await expect(page.getByTestId("tool-yt-dlp").getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    await expect(page.getByTestId("setup-install")).toBeDisabled();
    await expect(page.getByTestId("setup-done")).toHaveText("Tutto pronto!");
    for (const tool of ["yt-dlp", "deno", "ffmpeg", "whisper-cli"]) {
      await expect(page.getByTestId(`tool-${tool}`)).toHaveAttribute("data-tone", "ok");
    }

    await page.getByTestId("setup-continue").click();
    await expect(page.getByTestId("page-transcript")).toBeVisible();

    const install = (await recordedCalls(page)).find((c) => c.cmd === "install_tools");
    expect(install?.args.tools).toEqual(["yt-dlp", "deno", "ffmpeg", "whisper-cli"]);
  });

  test("a failed download can be retried", async ({ page }) => {
    const failure = {
      event: "failed",
      tool: "yt-dlp",
      error: { code: "network", message: "x", details: "getaddrinfo failed" },
    };
    const stillMissing = freshMachine.map((s) => (s.tool === "yt-dlp" ? s : { ...s, state: "ready" }));
    await installTauriMock(page, {
      get_tool_statuses: { result: freshMachine },
      install_tools: [
        { stream: { arg: "onEvent", messages: [{ event: "started", tool: "yt-dlp" }, failure] }, result: stillMissing },
        { stream: { arg: "onEvent", messages: [{ event: "done", tool: "yt-dlp", version: "2026.12.12" }] }, result: allReady },
      ],
    });
    await page.goto("/");
    await page.getByTestId("setup-install").click();

    await expect(page.getByTestId("setup-failed")).toContainText("Senza gli strumenti obbligatori");
    await expect(page.getByTestId("tool-yt-dlp")).toContainText("Problema di connessione");
    await page.getByTestId("tool-yt-dlp").getByText("Dettagli").click();
    await expect(page.getByTestId("tool-yt-dlp")).toContainText("getaddrinfo failed");

    await page.getByTestId("setup-install").click();
    await expect(page.getByTestId("setup-done")).toBeVisible();
  });

  test("optional tools can be skipped", async ({ page }) => {
    await installTauriMock(page, { get_tool_statuses: { result: optionalMissing } });
    await page.goto("/");
    await expect(page.getByTestId("tool-deno-state")).toContainText("Trovato nel sistema");
    await page.getByTestId("setup-skip").click();
    await expect(page.getByTestId("page-transcript")).toBeVisible();
  });

  test("already configured machine skips the setup screen", async ({ page }) => {
    await installTauriMock(page, {});
    await page.goto("/");
    await expect(page.getByTestId("page-transcript")).toBeVisible();
    await expect(page.getByTestId("setup-screen")).toHaveCount(0);
  });
});

test.describe("settings > tools", () => {
  test("shows tools, toggles system tools and updates yt-dlp", async ({ page }) => {
    await installTauriMock(page, {
      set_allow_system_tools: { result: { allowSystemTools: false, lastYtdlpCheck: null } },
      update_ytdlp: { result: { updated: true, version: "2027.01.05" }, delayMs: 500 },
    });
    await page.goto("/");
    await page.getByTestId("nav-settings").click();

    await expect(page.getByTestId("tool-yt-dlp-state")).toHaveText("Pronto · 2026.12.12");
    await expect(page.getByTestId("tool-ffmpeg-path")).toContainText("(di ytools)");

    await page.getByTestId("allow-system-tools").uncheck();
    await expect(page.getByTestId("allow-system-tools")).not.toBeChecked();

    await page.getByTestId("update-ytdlp").click();
    await expect(page.getByTestId("tools-notice")).toHaveText("Controllo aggiornamenti…");
    await expect(page.getByTestId("tools-notice")).toHaveText("yt-dlp aggiornato alla versione 2027.01.05.");

    const cmds = (await recordedCalls(page)).map((c) => c.cmd);
    expect(cmds).toContain("set_allow_system_tools");
    expect(cmds).toContain("update_ytdlp");
  });
});
