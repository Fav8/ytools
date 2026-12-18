# ytools

App desktop per YouTube: **transcript** e **download** dei video. Gira tutto sul tuo computer, senza chiavi API.

- **Transcript**: dai sottotitoli di YouTube oppure con Whisper in locale. Esporta in `.txt`, `.md`, `.srt` e `.vtt`.
- **Download**: video MP4 o solo audio MP3.

Al primo avvio ytools scarica gli strumenti che gli servono (yt-dlp, Deno, ffmpeg, whisper.cpp).

> Non c'è ancora una versione pubblica. Windows x64 e ARM64 sono le piattaforme principali; macOS (Apple Silicon) è sperimentale.

## Sviluppo

Servono Node 24, Rust stable e i [prerequisiti di Tauri](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev      # avvia l'app
npm run check          # typecheck, lint e test
npm run test:e2e:ui    # test end-to-end dell'interfaccia
npm run tauri build    # crea l'installer
```

Scelte di progetto e strategia di test: [docs/PLAN.md](docs/PLAN.md).

## Licenza

MIT
