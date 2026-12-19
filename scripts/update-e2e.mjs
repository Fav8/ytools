// Real update, on Windows: installs a fake old version, lets it find the new installer on a local
// server, clicks "update" in the real app and checks that the new version is installed and running.
// For CI only: it installs and removes ytools.
//
//   node scripts/update-e2e.mjs <old setup.exe> <new setup.exe, with its .sig next to it>
import { chromium } from "@playwright/test";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import http from "node:http";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

if (!process.env.CI) throw new Error("This script installs and removes ytools: run it only in CI.");
const [oldSetup, newSetup] = process.argv.slice(2);
const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const dir = path.join(process.env.LOCALAPPDATA, "ytools");
const exe = path.join(dir, "ytools.exe");
const DEBUG_PORT = 9333; // set by build-installer.mjs --old-version

const powershell = (command) =>
  execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const installedVersion = () => (existsSync(exe) ? powershell(`(Get-Item '${exe}').VersionInfo.ProductVersion`) : null);
const isRunning = () => powershell("@(Get-Process ytools -ErrorAction SilentlyContinue).Count") !== "0";
async function until(what, seconds, check) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(1000)) {
    const result = await check();
    if (result) return result;
  }
  throw new Error(`Timed out: ${what}`);
}
function equal(actual, expected, what) {
  if (actual !== expected) throw new Error(`${what}: expected ${expected}, got ${actual}`);
  console.log(`ok - ${what}: ${actual}`);
}

// The local "GitHub": first it serves a tampered installer, then the good one.
let tampered = true;
const good = readFileSync(newSetup);
const bad = Buffer.from(good);
bad[bad.length >> 1] ^= 0xff;
const platform = { x64: "windows-x86_64", arm64: "windows-aarch64" }[process.arch];
const server = http.createServer((req, res) => {
  if (req.url === "/latest.json") {
    const signature = readFileSync(`${newSetup}.sig`, "utf8").trim();
    res.end(JSON.stringify({ version, platforms: { [platform]: { signature, url: "http://127.0.0.1:8765/setup.exe" } } }));
  } else if (req.url === "/setup.exe") {
    res.end(tampered ? bad : good);
  } else {
    res.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(8765, "127.0.0.1", resolve));

const screenshots = "test-results/update";
mkdirSync(screenshots, { recursive: true });
let browser;
try {
  execFileSync(oldSetup, ["/S"], { timeout: 180_000 });
  equal(installedVersion(), "0.0.1", "old version installed");

  spawn(exe, { detached: true, stdio: "ignore" }).unref();
  browser = await until("the app did not open", 60, () =>
    chromium.connectOverCDP(`http://127.0.0.1:${DEBUG_PORT}`).catch(() => null),
  );
  const page = await until("no page in the app", 30, () => browser.contexts()[0]?.pages()[0]);
  const banner = page.getByTestId("update-banner");
  await banner.waitFor({ timeout: 60_000 });
  await page.screenshot({ path: `${screenshots}/offered.png` });
  if (!(await banner.innerText()).includes(version)) throw new Error("the banner does not name the new version");

  await page.getByTestId("update-install").click();
  const error = banner.getByTestId("error-box");
  await error.waitFor({ timeout: 60_000 });
  equal(await error.getAttribute("data-error-code"), "checksum_mismatch", "a tampered installer is refused");
  equal(installedVersion(), "0.0.1", "still the old version");

  tampered = false;
  await page.getByTestId("update-install").click();
  await until("the new version was not installed", 180, () => installedVersion() === version);
  console.log(`ok - updated to ${version}`);
  await until("ytools did not restart", 60, isRunning);
  await sleep(5000);
  if (!isRunning()) throw new Error("the new version closed right after starting");
  console.log("ok - the new version is running");
} catch (e) {
  console.error(powershell("Get-CimInstance Win32_Process | Where-Object Name -in 'ytools.exe','msedgewebview2.exe' | ForEach-Object { $_.CommandLine }"));
  throw e;
} finally {
  await browser?.close().catch(() => {});
  server.close();
  powershell("Get-Process ytools -ErrorAction SilentlyContinue | Stop-Process -Force; exit 0");
  if (existsSync(path.join(dir, "uninstall.exe"))) execFileSync(path.join(dir, "uninstall.exe"), ["/S"]);
}
