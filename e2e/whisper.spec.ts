import { expect, test } from "@playwright/test";
import { installTauriMock, recordedCalls } from "./mock-tauri";
import { infoNoSubs, models, settings, transcriptWhisper, whisperEvents } from "../src/test/fixtures";

const base = {
  get_models: { result: models },
  get_settings: { result: settings },
  get_video_info: { result: infoNoSubs },
  cancel_whisper: { result: true },
};

async function openVideo(page: import("@playwright/test").Page) {
  await page.goto("/");
  await page.getByTestId("url-input").fill("https://youtu.be/NoSubs12345");
  await page.getByTestId("submit").click();
  await expect(page.getByTestId("no-subtitles")).toBeVisible();
}

test.describe("local transcription with Whisper", () => {
  test("video without subtitles: progress, live preview, final transcript", async ({ page }) => {
    await installTauriMock(page, {
      ...base,
      // Pause in the middle of the transcription (after the first segment) to look at the UI.
      transcribe_with_whisper: {
        stream: { arg: "onEvent", messages: whisperEvents, intervalMs: 20, holdAfter: { index: 8, ms: 2500 } },
        result: transcriptWhisper,
      },
    });
    await openVideo(page);

    await expect(page.getByTestId("whisper-model-info")).toContainText("il modello small (465,0 MB) verrà scaricato");
    await expect(page.getByTestId("whisper-language")).toHaveValue("it");
    await page.getByTestId("whisper").click();

    const panel = page.getByTestId("whisper-progress");
    await expect(panel.getByTestId("whisper-stage")).toHaveText("Trascrivo… 40%");
    await expect(panel.getByTestId("whisper-segment")).toHaveCount(1);
    await expect(panel.getByTestId("whisper-eta")).toBeVisible();
    await expect(page.getByTestId("badge-transcript")).toHaveText("40%");
    await expect(page.getByTestId("whisper")).toBeDisabled();

    await expect(page.getByTestId("transcript-source")).toHaveText("Whisper in locale (small)", { timeout: 10_000 });
    await expect(panel).toHaveCount(0);
    await expect(page.getByTestId("badge-transcript")).toHaveCount(0);
    await expect(page.getByTestId("paragraph")).toHaveCount(2);

    const req = (await recordedCalls(page)).find((c) => c.cmd === "transcribe_with_whisper");
    expect(req?.args.request).toEqual({ url: infoNoSubs.url, model: null, language: "it" });
  });

  test("keeps running while the user visits other sections", async ({ page }) => {
    await installTauriMock(page, {
      ...base,
      transcribe_with_whisper: {
        stream: { arg: "onEvent", messages: whisperEvents, intervalMs: 20, holdAfter: { index: 8, ms: 2500 } },
        result: transcriptWhisper,
      },
    });
    await openVideo(page);
    await page.getByTestId("whisper").click();
    await expect(page.getByTestId("badge-transcript")).toHaveText("40%");

    await page.getByTestId("nav-download").click();
    await expect(page.getByTestId("page-download")).toBeVisible();
    await expect(page.getByTestId("badge-transcript")).toHaveText("40%");

    await expect(page.getByTestId("badge-transcript")).toHaveCount(0, { timeout: 10_000 });
    await page.getByTestId("nav-transcript").click();
    await expect(page.getByTestId("transcript-source")).toHaveText("Whisper in locale (small)");
  });

  test("cancel", async ({ page }) => {
    await installTauriMock(page, {
      ...base,
      transcribe_with_whisper: {
        stream: { arg: "onEvent", messages: whisperEvents.slice(0, 6) },
        delayMs: 1500,
        error: { code: "cancelled", message: "cancelled", details: null },
      },
    });
    await openVideo(page);
    await page.getByTestId("whisper").click();
    await page.getByTestId("whisper-cancel").click();
    await expect(page.getByTestId("whisper-cancelled")).toHaveText("Trascrizione annullata.");
    await expect(page.getByTestId("whisper")).toBeEnabled();
    expect((await recordedCalls(page)).map((c) => c.cmd)).toContain("cancel_whisper");
  });

  test("errors are explained", async ({ page }) => {
    await installTauriMock(page, {
      ...base,
      transcribe_with_whisper: {
        error: { code: "tool_failed", message: "whisper-cli failed", details: "error: failed to load model" },
      },
    });
    await openVideo(page);
    await page.getByTestId("whisper").click();
    const box = page.getByTestId("error-box");
    await expect(box).toBeVisible();
    await box.getByText("Dettagli").click();
    await expect(box).toContainText("failed to load model");
  });
});

test.describe("settings > local transcription", () => {
  test("choose, download and delete models", async ({ page }) => {
    const installedSmall = models.map((m) => (m.id === "small" ? { ...m, installed: true } : m));
    await installTauriMock(page, {
      ...base,
      set_whisper_model: { result: { ...settings, whisperModel: "large-v3-turbo" } },
      download_model: {
        stream: { arg: "onProgress", messages: [{ downloaded: 100, total: 400 }], holdAfter: { index: 0, ms: 1500 } },
        result: installedSmall,
      },
      delete_model: { result: installedSmall.map((m) => (m.id === "base" ? { ...m, installed: false } : m)) },
    });
    await page.goto("/");
    await page.getByTestId("nav-settings").click();

    await expect(page.getByTestId("model-small-select")).toBeChecked();
    await page.getByTestId("model-large-v3-turbo-select").check();
    await expect(page.getByTestId("model-large-v3-turbo-select")).toBeChecked();

    await page.getByTestId("model-small-download").click();
    await expect(page.getByTestId("model-small").getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25");
    await expect(page.getByTestId("model-small-installed")).toBeVisible();

    await page.getByTestId("model-base-delete").click();
    await expect(page.getByTestId("model-base-installed")).toHaveCount(0);
  });
});
