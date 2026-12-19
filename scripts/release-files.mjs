// The files of a release: names, updater manifest (latest.json) and notes.

export const PLATFORMS = {
  "windows-x86_64": (v) => `ytools_${v}_x64-setup.exe`,
  "windows-aarch64": (v) => `ytools_${v}_arm64-setup.exe`,
  "darwin-aarch64": (v) => `ytools_${v}_aarch64.app.tar.gz`,
};

/** `signatures`: platform -> content of the .sig file. Every platform must be there. */
export function updateManifest({ version, date, baseUrl, signatures }) {
  const platforms = {};
  for (const [platform, name] of Object.entries(PLATFORMS)) {
    const signature = signatures[platform]?.trim();
    if (!signature) throw new Error(`missing signature for ${platform}`);
    platforms[platform] = { signature, url: `${baseUrl}/${name(version)}` };
  }
  return { version, pub_date: date, platforms };
}

export function releaseNotes({ version, baseUrl }) {
  return `## Quale file scarico?

| Computer | File |
|---|---|
| **Windows (Intel/AMD)**, la maggior parte dei PC | [ytools_${version}_x64-setup.exe](${baseUrl}/ytools_${version}_x64-setup.exe) |
| **Windows (ARM, es. Snapdragon)** | [ytools_${version}_arm64-setup.exe](${baseUrl}/ytools_${version}_arm64-setup.exe) |
| **Mac Apple Silicon** (sperimentale) | [ytools_${version}_aarch64.dmg](${baseUrl}/ytools_${version}_aarch64.dmg) |

Gli altri file servono all'aggiornamento automatico.

**Windows:** l'app non è firmata, quindi può comparire un avviso di SmartScreen. Scegli *Ulteriori informazioni* → *Esegui comunque*.

**Mac:** al primo avvio macOS blocca l'app. Vai in *Impostazioni di Sistema → Privacy e sicurezza* e scegli *Apri comunque*. Su Mac ffmpeg va installato a parte e la trascrizione con Whisper non è ancora disponibile.
`;
}
