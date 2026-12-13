import { defineConfig, devices } from "@playwright/test";

/**
 * Fast UI end-to-end tests: the real frontend runs in a browser against the Vite dev server,
 * with the Tauri backend mocked (see e2e/fixtures). Full-app E2E with the real Rust backend
 * lives in e2e-app/ and runs through tauri-driver.
 */
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: "http://localhost:1420",
    trace: "retain-on-failure",
    locale: "it-IT",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "npm run dev",
    url: "http://localhost:1420",
    reuseExistingServer: !process.env.CI,
  },
});
