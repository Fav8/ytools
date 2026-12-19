import { readFileSync } from "node:fs";
import { PLATFORMS, releaseNotes, updateManifest } from "./release-files.mjs";

const baseUrl = "https://example.com/v1.2.3";
const signatures = { "windows-x86_64": "sx\n", "windows-aarch64": "sa", "darwin-aarch64": "sm" };

describe("release files", () => {
  it("describes the update of every platform", () => {
    const m = updateManifest({ version: "1.2.3", date: "2026-12-19T00:00:00Z", baseUrl, signatures });
    expect(m.version).toBe("1.2.3");
    expect(m.platforms["windows-x86_64"]).toEqual({ signature: "sx", url: `${baseUrl}/ytools_1.2.3_x64-setup.exe` });
    expect(m.platforms["windows-aarch64"].url).toContain("_arm64-setup.exe");
    expect(Object.keys(m.platforms)).toEqual(Object.keys(PLATFORMS));
  });

  it("refuses a release with a platform missing", () => {
    expect(() => updateManifest({ version: "1.2.3", date: "", baseUrl, signatures: { ...signatures, "darwin-aarch64": "" } })).toThrow("darwin-aarch64");
  });

  it("links the installers in the notes", () => {
    expect(releaseNotes({ version: "1.2.3", baseUrl })).toContain(`(${baseUrl}/ytools_1.2.3_x64-setup.exe)`);
  });

  it("has the same version everywhere", () => {
    const { version } = JSON.parse(readFileSync("package.json", "utf8"));
    expect(JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version).toBe(version);
    expect(readFileSync("src-tauri/Cargo.toml", "utf8")).toContain(`\nversion = "${version}"`);
  });
});
