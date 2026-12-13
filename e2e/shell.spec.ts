import { expect, test } from "@playwright/test";
import { installTauriMock } from "./mock-tauri";

test.beforeEach(async ({ page }) => {
  await installTauriMock(page, {});
});

test.describe("app shell", () => {
  test("starts on Transcript and navigates through every section", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByTestId("page-transcript")).toBeVisible();

    await page.getByTestId("nav-download").click();
    await expect(page.getByTestId("page-download")).toBeVisible();

    await page.getByTestId("nav-settings").click();
    await expect(page.getByTestId("page-settings")).toBeVisible();
  });

  test("follows the system language and lets the user override it", async ({ page }) => {
    await page.goto("/");
    await page.getByTestId("nav-settings").click();
    await expect(page.getByRole("heading", { name: "Impostazioni" })).toBeVisible();

    await page.getByTestId("language-select").selectOption("en");
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();

    // The choice survives a reload.
    await page.reload();
    await page.getByTestId("nav-settings").click();
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  });
});

test.describe("english system locale", () => {
  test.use({ locale: "en-US" });

  test("uses English when the system is English", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByTestId("nav-settings")).toHaveText("Settings");
  });
});
