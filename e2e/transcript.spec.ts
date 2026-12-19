import { expect, test } from "@playwright/test";
import { clipboardText, installTauriMock, recordedCalls, type Scenario } from "./mock-tauri";
import { infoAutoOnly, infoNoSubs, transcriptEn, transcriptIt, VIDEO_URL } from "../src/test/fixtures";

const happy: Scenario = {
  get_video_info: { result: infoAutoOnly, delayMs: 1500 },
  get_youtube_transcript: [{ result: transcriptIt, delayMs: 1500 }, { result: transcriptEn }],
  render_transcript: { result: "[00:00] I fatti importanti da sapere sulla Rivoluzione francese." },
  "plugin:dialog|save": { result: "C:\\Users\\me\\Desktop\\rivoluzione.md" },
  export_transcript: { result: null },
  "plugin:opener|open_url": { result: null },
};

test.describe("transcript from YouTube subtitles", () => {
  test("full happy path: link -> loading -> transcript -> copy -> export", async ({ page }) => {
    await installTauriMock(page, happy);
    await page.goto("/");

    await page.getByTestId("url-input").fill(VIDEO_URL);
    await page.getByTestId("submit").click();

    // Loading states are visible to the user.
    await expect(page.getByTestId("loading")).toContainText("Leggo le informazioni del video");
    await expect(page.getByTestId("loading")).toContainText("Scarico i sottotitoli");

    await expect(page.getByTestId("video-title")).toHaveText(infoAutoOnly.title);
    await expect(page.getByTestId("transcript-source")).toHaveText("Sottotitoli automatici di YouTube");
    await expect(page.getByTestId("paragraph")).toHaveCount(2);
    await expect(page.getByTestId("paragraph").first()).toContainText("I fatti importanti da sapere");

    // Copy all.
    await page.getByTestId("copy-all").click();
    await expect(page.getByTestId("notice")).toHaveText("Copiato!");
    expect(await clipboardText(page)).toContain("I fatti importanti");

    // Export as Markdown.
    await page.getByTestId("export-md").click();
    await expect(page.getByTestId("notice")).toContainText("Salvato in C:\\Users\\me\\Desktop\\rivoluzione.md");

    const background = ["get_tool_statuses", "get_models", "get_settings", "get_download_dir", "check_app_update"];
    const cmds = (await recordedCalls(page)).map((c) => c.cmd).filter((c) => !background.includes(c));
    expect(cmds).toEqual([
      "get_video_info",
      "get_youtube_transcript",
      "render_transcript",
      "plugin:dialog|save",
      "export_transcript",
    ]);
  });

  test("switching track reloads the text", async ({ page }) => {
    await installTauriMock(page, happy);
    await page.goto("/");
    await page.getByTestId("url-input").fill(VIDEO_URL);
    await page.getByTestId("submit").click();
    await expect(page.getByTestId("paragraph")).toHaveCount(2);

    await page.getByTestId("track-select").selectOption({ label: "English (United States) (Original) (automatici)" });
    await expect(page.getByTestId("paragraph")).toHaveCount(1);
    await expect(page.getByTestId("paragraph")).toContainText("The important facts.");
  });

  test("timestamps open YouTube at the right second and can be hidden", async ({ page }) => {
    await installTauriMock(page, happy);
    await page.goto("/");
    await page.getByTestId("url-input").fill(VIDEO_URL);
    await page.getByTestId("submit").click();

    await page.getByTestId("timestamp").nth(1).click();
    const calls = await recordedCalls(page);
    expect(calls.at(-1)).toEqual({
      cmd: "plugin:opener|open_url",
      args: { url: "https://www.youtube.com/watch?v=YtnTx5MqlRM&t=65s" },
    });

    await page.getByTestId("toggle-timestamps").uncheck();
    await expect(page.getByTestId("timestamp")).toHaveCount(0);
  });

  test("video without subtitles", async ({ page }) => {
    await installTauriMock(page, { get_video_info: { result: infoNoSubs } });
    await page.goto("/");
    await page.getByTestId("url-input").fill("https://youtu.be/NoSubs12345");
    await page.getByTestId("submit").click();
    await expect(page.getByTestId("no-subtitles")).toBeVisible();
    await expect(page.getByTestId("transcript-view")).toHaveCount(0);
  });

  const errorCases: [string, string][] = [
    ["invalid_url", "Il link non è un video YouTube valido."],
    ["bot_check", "YouTube ha chiesto di confermare che non sei un bot"],
    ["private_video", "Questo video è privato."],
    ["age_restricted", "limite di età"],
    ["geo_blocked", "non è disponibile nel tuo paese"],
    ["network", "Problema di connessione"],
    ["tool_missing", "Manca uno strumento necessario"],
  ];
  for (const [code, text] of errorCases) {
    test(`error ${code} is explained to the user`, async ({ page }) => {
      await installTauriMock(page, {
        get_video_info: { error: { code, message: "x", details: `stderr for ${code}` } },
      });
      await page.goto("/");
      await page.getByTestId("url-input").fill(VIDEO_URL);
      await page.getByTestId("submit").click();
      const box = page.getByTestId("error-box");
      await expect(box).toContainText(text);
      await box.getByText("Dettagli").click();
      await expect(box).toContainText(`stderr for ${code}`);
    });
  }

  test("works in English too", async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem("ytools.language", "en"));
    await installTauriMock(page, happy);
    await page.goto("/");
    await expect(page.getByTestId("submit")).toHaveText("Get transcript");
    await page.getByTestId("url-input").fill(VIDEO_URL);
    await page.getByTestId("submit").click();
    await expect(page.getByTestId("transcript-source")).toHaveText("YouTube automatic captions");
    await expect(page.getByTestId("transcript-stats")).toHaveText("2 paragraphs · 12 words");
  });
});
