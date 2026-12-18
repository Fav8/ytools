import { expect, test, type Page } from "@playwright/test";
import { installTauriMock, recordedCalls } from "./mock-tauri";
import { DOWNLOAD_DIR, downloadedVideo, downloadEvents, settings, VIDEO_URL } from "../src/test/fixtures";

async function openDownload(page: Page) {
  await page.goto("/");
  await page.getByTestId("nav-download").click();
  await expect(page.getByTestId("download-folder")).toHaveText(DOWNLOAD_DIR);
  await page.getByTestId("download-url").fill(VIDEO_URL);
}

test.describe("download", () => {
  test("video: progress, badge while browsing, file shown in its folder", async ({ page }) => {
    await installTauriMock(page, {
      start_download: {
        stream: { arg: "onEvent", messages: downloadEvents, holdAfter: { index: 2, ms: 2500 } },
        result: downloadedVideo,
      },
      "plugin:opener|reveal_item_in_dir": { result: null },
    });
    await openDownload(page);
    await page.getByTestId("download-submit").click();

    await expect(page.getByTestId("download-stage")).toHaveText("Scarico… 42%");
    await expect(page.getByTestId("download-speed")).toHaveText("5,0 MB/s");
    await page.getByTestId("nav-transcript").click();
    await expect(page.getByTestId("badge-download")).toHaveText("42%");
    await expect(page.getByTestId("badge-download")).toHaveCount(0, { timeout: 10_000 });

    await page.getByTestId("nav-download").click();
    await expect(page.getByTestId("download-done")).toContainText(downloadedVideo.path);
    await page.getByTestId("download-reveal").click();

    const calls = await recordedCalls(page);
    expect(calls.find((c) => c.cmd === "start_download")?.args.request).toEqual({
      url: VIDEO_URL,
      kind: "video",
      folder: DOWNLOAD_DIR,
    });
    expect(calls.at(-1)?.cmd).toBe("plugin:opener|reveal_item_in_dir");
  });

  test("audio in another folder", async ({ page }) => {
    await installTauriMock(page, {
      "plugin:dialog|open": { result: "D:\\Musica" },
      set_download_dir: { result: { ...settings, downloadDir: "D:\\Musica" } },
      start_download: { result: { path: "D:\\Musica\\x.mp3", sizeBytes: 2_000_000 } },
    });
    await openDownload(page);
    await page.getByTestId("download-change-folder").click();
    await expect(page.getByTestId("download-folder")).toHaveText("D:\\Musica");
    await page.getByTestId("download-kind-audio").check();
    await page.getByTestId("download-submit").click();
    await expect(page.getByTestId("download-done")).toContainText("x.mp3");
    const req = (await recordedCalls(page)).find((c) => c.cmd === "start_download");
    expect(req?.args.request).toMatchObject({ kind: "audio", folder: "D:\\Musica" });
  });

  test("cancel, then a failed attempt is explained", async ({ page }) => {
    await installTauriMock(page, {
      cancel_download: { result: true },
      start_download: [
        {
          stream: { arg: "onEvent", messages: downloadEvents.slice(0, 2) },
          delayMs: 1500,
          error: { code: "cancelled", message: "cancelled", details: null },
        },
        { error: { code: "unavailable", message: "x", details: null } },
      ],
    });
    await openDownload(page);
    await page.getByTestId("download-submit").click();
    await page.getByTestId("download-cancel").click();
    await expect(page.getByTestId("download-cancelled")).toBeVisible();
    expect((await recordedCalls(page)).map((c) => c.cmd)).toContain("cancel_download");

    await page.getByTestId("download-submit").click();
    await expect(page.getByTestId("error-box")).toContainText("Il video non è disponibile");
    await expect(page.getByTestId("download-cancelled")).toHaveCount(0);
  });
});
