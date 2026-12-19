// node scripts/prepare-release.mjs <folder with the built files> <owner/repo>
// Adds latest.json and notes.md to the folder.
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { PLATFORMS, releaseNotes, updateManifest } from "./release-files.mjs";

const [dir, repo] = process.argv.slice(2);
const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const baseUrl = `https://github.com/${repo}/releases/download/v${version}`;
const signatures = Object.fromEntries(
  Object.entries(PLATFORMS).map(([platform, name]) => [platform, readFileSync(path.join(dir, `${name(version)}.sig`), "utf8")]),
);
const manifest = updateManifest({ version, date: new Date().toISOString(), baseUrl, signatures });
writeFileSync(path.join(dir, "latest.json"), JSON.stringify(manifest, null, 2));
writeFileSync(path.join(dir, "notes.md"), releaseNotes({ version, baseUrl }));
