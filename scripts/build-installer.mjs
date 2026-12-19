// Builds the installer for this machine's platform and architecture.
//
//   node scripts/build-installer.mjs                 unsigned, for trying it out
//   node scripts/build-installer.mjs --signed        with the signed files used by the updater
//                                                    (needs TAURI_SIGNING_PRIVATE_KEY)
//   node scripts/build-installer.mjs --old-version   a fake version 0.0.1 that looks for updates
//                                                    on this computer, for scripts/update-e2e.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import path from "node:path";

const flags = new Set(process.argv.slice(2));
const windows = process.platform === "win32";
const config = { bundle: {} };

/** whisper-cli needs the Visual C++ runtime, missing on a clean Windows: ship it with ytools. */
function copyVcRuntime() {
  const vswhere = "C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe";
  const roots = execFileSync(vswhere, ["-products", "*", "-sort", "-property", "installationPath"], { encoding: "utf8" })
    .split(/\r?\n/)
    .filter(Boolean);
  const target = "src-tauri/vcruntime";
  rmSync(target, { recursive: true, force: true });
  mkdirSync(target);
  const wanted = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll"];
  for (const root of roots) {
    const redist = path.join(root, "VC/Redist/MSVC");
    let versions = [];
    try {
      versions = readdirSync(redist).filter((v) => /^\d+\./.test(v));
    } catch {
      continue;
    }
    versions.sort((a, b) => b.localeCompare(a, "en", { numeric: true }));
    for (const version of versions) {
      const arch = path.join(redist, version, process.arch);
      let folders = [];
      try {
        folders = readdirSync(arch).filter((d) => /\.(CRT|OPENMP)$/i.test(d));
      } catch {
        continue;
      }
      const found = new Map(folders.flatMap((d) => readdirSync(path.join(arch, d)).map((f) => [f.toLowerCase(), path.join(arch, d, f)])));
      if (wanted.every((f) => found.has(f))) {
        for (const f of wanted) copyFileSync(found.get(f), path.join(target, f));
        console.log(`Visual C++ runtime from ${arch}`);
        return;
      }
    }
  }
  throw new Error(`Visual C++ redistributable files for ${process.arch} not found`);
}

if (windows) {
  copyVcRuntime();
  config.bundle.resources = { "vcruntime/*.dll": "vcruntime/" };
}
if (flags.has("--signed")) {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) throw new Error("TAURI_SIGNING_PRIVATE_KEY is not set");
  config.bundle.createUpdaterArtifacts = true;
}
if (flags.has("--old-version")) {
  config.version = "0.0.1";
  // Lets the test drive the window. Set here because WebView2 may ignore the equivalent
  // environment variable (it did on the GitHub runners).
  const { app } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  config.app = { windows: app.windows.map((w) => ({ ...w, additionalBrowserArgs: "--remote-debugging-port=9333" })) };
  config.plugins = {
    updater: { endpoints: ["http://127.0.0.1:8765/latest.json"], dangerousInsecureTransportProtocol: true },
  };
}

execFileSync(
  process.execPath,
  ["node_modules/@tauri-apps/cli/tauri.js", "build", "--bundles", windows ? "nsis" : "app,dmg", "--config", JSON.stringify(config)],
  { stdio: "inherit" },
);
