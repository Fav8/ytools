import { expect, test } from "@playwright/test";
import { installTauriMock } from "./mock-tauri";

test("a new version is offered, downloaded and installed on request", async ({ page }) => {
  await installTauriMock(page, {
    check_app_update: { result: { version: "0.2.0" } },
    install_app_update: {
      stream: { arg: "onProgress", messages: [{ downloaded: 1, total: 2 }], holdAfter: { index: 0, ms: 1500 } },
      error: { code: "network", message: "connection lost", details: null },
    },
  });
  await page.goto("/");
  const banner = page.getByTestId("update-banner");
  await expect(banner).toContainText("0.2.0");
  await page.getByTestId("update-install").click();
  await expect(banner).toContainText("50%");
  await expect(banner.getByTestId("error-box")).toHaveAttribute("data-error-code", "network");
  await page.getByTestId("update-later").click();
  await expect(banner).toBeHidden();
});
