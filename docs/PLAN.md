# ytools — Piano v1

App desktop con strumenti per YouTube: **transcript** (priorità) e **download**. Tutto in locale, nessuna API key.

## 1. Stack e distribuzione

| Area | Scelta |
|---|---|
| Shell | Tauri 2 (backend Rust) |
| Frontend | React + TypeScript + Vite + Tailwind + shadcn/ui |
| i18n | `i18next`, IT + EN, default dalla lingua di sistema, modificabile in Impostazioni |
| Repo | GitHub pubblico, licenza MIT |
| CI/CD | GitHub Actions, build native per piattaforma |
| Target | Windows x64, Windows ARM64 (runner `windows-11-arm`), macOS Apple Silicon (**sperimentale, non testato**) |
| Fuori target | macOS Intel, Linux (per ora) |
| Firma codice | Nessuna in v1 (istruzioni SmartScreen/Gatekeeper nelle release notes) |
| Release | GitHub Releases, installer etichettati "Windows (Intel/AMD)" e "Windows (ARM, es. Snapdragon)" |
| Aggiornamenti | Tauri updater con `latest.json` per architettura (`windows-x86_64`, `windows-aarch64`, `darwin-aarch64`) |
| Installer | Leggero (~15 MB): nessun sidecar né modello incluso |

## 2. Dipendenze esterne (setup al primo avvio)

Schermata "Configurazione iniziale" con stato per ciascuna dipendenza (✓ trovato nel sistema / ⬇ download / ✓ installato).

| Dipendenza | Strategia |
|---|---|
| **yt-dlp** | Cerca nel `PATH`; altrimenti scarica l'ultima release ufficiale in `%APPDATA%\ytools\bin`. Auto-update in background (1×/giorno o dopo un errore) + bottone "Aggiorna yt-dlp". |
| **Deno** | Richiesto da yt-dlp per YouTube. Cerca nel `PATH` **e verifica la versione minima (2.x)**; altrimenti scarica. |
| **ffmpeg** | Cerca nel `PATH` (`ffmpeg -version` deve rispondere); altrimenti scarica. |
| **whisper-cli** | Sidecar scaricato. x64: Vulkan compilato da noi in CI + CPU ufficiale come ripiego. ARM64: CPU ufficiale (la build Adreno/OpenCL va in crash, vedi `docs/SPIKE.md`). macOS: Metal. **Su ARM deve essere nativo**: x64 emulato è troppo lento. |
| **Modelli Whisper** | Scaricati da Hugging Face solo al primo uso di Whisper, con verifica hash. Default `small`; disponibili `base`, `large-v3-turbo`. Gestione/cancellazione in Impostazioni. |

**Implementato in M1** (dettagli in `src-tauri/src/setup/`):
- Installazione in `%LOCALAPPDATA%\\it.ytools.app\\bin` (yt-dlp e Deno nella radice, `ffmpeg/` e `whisper/` in sottocartelle con le loro DLL), registro in `installed.json`.
- Verifica SHA-256 obbligatoria: hash fissati nel codice per le versioni bloccate (Deno 2.9.9, whisper.cpp b5907), file di checksum ufficiali per quelle "latest" (`SHA2-256SUMS` di yt-dlp, `checksums.sha256` di FFmpeg). Un file che non corrisponde viene scartato.
- **yt-dlp e whisper-cli sono sempre quelli di ytools** (mai quelli di sistema): yt-dlp perché deve restare aggiornato, whisper-cli perché serve una build specifica. Deno e ffmpeg di sistema vengono usati se compatibili e se l’utente non lo disattiva.
- ffmpeg: build BtbN **LGPL "shared"** (57 MB ARM64 / 82 MB x64 invece di 119/171 MB della build statica).
- macOS: per ora solo yt-dlp e Deno; ffmpeg va installato dall’utente (es. Homebrew) e whisper-cli richiede una build nostra (M3/M5).
- Download in parallelo; un primo setup completo reale su ARM64 richiede ~60 s.

- Dove un binario ARM64 ufficiale non esiste, si usa quello x64 sotto emulazione Prism (accettabile per yt-dlp/Deno/ffmpeg, **non** per whisper-cli).
- Impostazioni: toggle "Usa sempre versioni interne" + percorso effettivo di ogni strumento (debug).

## 3. Funzionalità v1

### Transcript
1. Input URL → metadati via yt-dlp (titolo, durata, miniatura, tracce sottotitoli disponibili).
2. **Prima i sottotitoli YouTube** (manuali > automatici), scelta della traccia se ce ne sono più di una.
3. **Fallback / su richiesta: Whisper locale** (bottone "Ritrascrivi con Whisper" sempre visibile).
   - Scarica solo l'audio → ffmpeg → WAV mono 16 kHz in cartella temporanea (pulita sempre, anche su errore/annulla).
   - `whisper-cli` con output a segmenti letto da stdout → **streaming del testo nella UI** + percentuale reale + tempo stimato rimanente.
   - Accelerazione: Vulkan (x64) / Metal (Mac), fallback automatico CPU. ARM: CPU di default.
   - Lingua: auto-detect, forzabile.
   - Annulla in qualsiasi momento.
4. Output: testo a paragrafi con **timestamp cliccabili** (aprono YouTube a quel secondo), mostrabili/nascondibili.
5. Azioni: **Copia tutto**, export `.txt`, `.md`, `.srt`, `.vtt`.

### Download
- URL → "Video (migliore, MP4)" oppure "Solo audio (MP3)", progress bar, scelta cartella.

**Implementato in M4:**
- Video: risoluzione massima; a parità di risoluzione H.264 + AAC, compatibili con ogni player ed editor (AV1/VP9 solo oltre 1080p o se manca H.264).
- Il lavoro avviene in una cartella temporanea: nella cartella scelta arriva solo il file finito.
- Un download alla volta; le dirette sono rifiutate.
- Annullare termina l'intero albero di processi (Job Object su Windows): `yt-dlp.exe` avvia un secondo processo che altrimenti continuerebbe a scaricare. Vale anche per Whisper. Su Mac si usa un gruppo di processi.

### Release e aggiornamenti (M5)
- `.github/workflows/ci.yml`: test e installer non firmati a ogni push. `release.yml`: un tag `vX.Y.Z` crea una release **in bozza**; gli utenti ricevono l’aggiornamento solo quando viene pubblicata.
- Per una nuova versione: aggiornare il numero in `package.json`, `tauri.conf.json` e `Cargo.toml`, push, attendere la CI verde, poi creare il tag.
- Gli aggiornamenti sono firmati. La chiave privata sta nel segreto `TAURI_SIGNING_PRIVATE_KEY` e in un backup del proprietario: se si perde, le app installate non possono più aggiornarsi da sole.
- Su Windows ogni release prova un aggiornamento vero (`scripts/update-e2e.mjs`): vecchia versione installata, installer manomesso rifiutato, installer corretto installato e app riavviata.
- Il runtime Visual C++ richiesto da whisper-cli viene installato insieme a ytools.

### Concorrenza e ciclo di vita
- Una sola trascrizione Whisper alla volta; download e trascrizione possono girare in parallelo.
- Cambiare sezione non interrompe i job; indicatore di progresso nella sidebar.
- Notifica di sistema al completamento.
- Chiusura app durante una trascrizione → dialog di conferma (se si conferma, il lavoro è perso).

### Errori
Errori di yt-dlp mappati in messaggi leggibili (IT/EN): login richiesto / età, video privato, non disponibile nel paese, blocco anti-bot, URL non valido, rete assente. Mai stderr grezzo all'utente (disponibile in un "Dettagli" espandibile).

### Fuori dalla v1
Cronologia, cookie/login, playlist/code/batch, traduzione, riassunti AI, speaker diarization, file locali, firma del codice, macOS Intel, system tray.

## 4. Architettura (bozza)

```
src-tauri/src/
  deps/        rilevamento, versioning, download, update dei binari esterni
  ytdlp/       wrapper yt-dlp: metadati, sottotitoli, download audio/video, parsing progress, mappatura errori
  whisper/     wrapper whisper-cli: avvio, parsing segmenti/progress da stdout, cancellazione, scelta backend
  models/      catalogo modelli, download con hash, gestione su disco
  transcript/  modello dati Segment, parsing VTT/json3, raggruppamento in paragrafi, export txt/md/srt/vtt
  jobs/        job manager (stato, eventi verso il frontend, cancellazione, pulizia temp)
src/
  features/transcript, features/download, features/settings, features/setup
  i18n/ (it.json, en.json)
```

Tutti i processi esterni passano da un'astrazione `ProcessRunner` (trait) iniettabile → nei test si sostituisce con sidecar finti.

## 5. Strategia di test

Obiettivo: **ogni funzionalità coperta a più livelli, e un set di test end-to-end reali**. La CI blocca il merge se un livello fallisce.

### 5.1 Unit test Rust (`cargo test`, ogni PR, tutte le piattaforme)
- Parsing sottotitoli YouTube (VTT, json3) inclusi casi patologici: righe duplicate dei sottotitoli automatici, tag inline, timestamp sovrapposti, caratteri unicode/emoji.
- Raggruppamento segmenti → paragrafi.
- Exporter `.txt/.md/.srt/.vtt`: snapshot test (`insta`) + validazione formato (numerazione SRT, formato `HH:MM:SS,mmm` vs `HH:MM:SS.mmm`, video > 1h, testo vuoto).
- Parsing progress yt-dlp e segmenti/progress whisper-cli da output registrati (fixture reali raccolte nello spike).
- Mappatura errori yt-dlp → codici errore (una fixture stderr reale per ogni caso).
- Parsing/confronto versioni (Deno 2.x, ffmpeg, yt-dlp) e logica "sistema vs interno".
- Selezione asset per piattaforma/architettura (x64, arm64, fallback emulato, whisper mai emulato).
- Verifica hash modelli; download ripreso/corrotto.
- Property test (`proptest`) su parser timestamp e exporter.

### 5.2 Test di integrazione Rust (ogni PR)
- **Sidecar finti**: piccoli binari di test che imitano yt-dlp/whisper-cli/ffmpeg (stampano progress, segmenti, errori, si bloccano, escono con codici diversi) controllati da variabili d'ambiente.
- Scenari: pipeline completa sottotitoli → transcript; fallback a Whisper quando mancano i sottotitoli; annullamento a metà con verifica di kill del processo e **pulizia dei file temporanei**; crash del sidecar; download dipendenze con server HTTP locale (`wiremock`) incluso hash errato, 404, rete interrotta; aggiornamento yt-dlp.
- Concorrenza: seconda trascrizione Whisper rifiutata, download + trascrizione in parallelo.

### 5.3 Test frontend (Vitest + React Testing Library, ogni PR)
- Componenti: stati di caricamento/errore/streaming, toggle timestamp, copia, dialog di chiusura.
- IPC Tauri mockato con `@tauri-apps/api/mocks` (`mockIPC`).
- **i18n**: test che fallisce se `it.json` e `en.json` non hanno le stesse chiavi o se ci sono chiavi usate nel codice ma mancanti.

### 5.4 E2E UI veloci (Playwright su Vite dev server, ogni PR)
- Frontend reale nel browser con backend Tauri mockato via `mockIPC` ed eventi simulati.
- Flussi: setup iniziale, transcript da sottotitoli, fallback Whisper con streaming, annulla, export, download, cambio lingua UI, tutti i messaggi d'errore.

### 5.5 E2E sull'app vera (WebdriverIO + `tauri-driver`, Windows x64 e ARM64, ogni PR)
- App Tauri compilata, **con sidecar finti** (deterministici, senza rete): stessi flussi di 5.4 ma attraverso Rust, processi reali, file system reale, eventi reali.
- Verifica file esportati su disco, file temporanei rimossi, dialog di chiusura.
- Nota: `tauri-driver` non supporta macOS → il Mac resta coperto solo dai livelli 5.1–5.4.

### 5.6 E2E reali "live" (nightly + prima di ogni release, non bloccanti per le PR)
- Binari veri (yt-dlp, Deno, ffmpeg, whisper-cli) scaricati dal flusso di setup reale, modello `tiny`/`base` per velocità.
- Video pubblici brevi e stabili (es. pochi secondi, licenza CC) in un file di fixture: uno con sottotitoli manuali, uno solo automatici, uno senza sottotitoli (→ Whisper), uno in italiano.
- Asserzioni robuste (parole chiave attese, durata, formato export), non testo esatto.
- Rischio noto: gli IP dei runner GitHub vengono spesso bloccati da YouTube (anti-bot). Se succede, il job viene marcato "skipped/blocked", non "failed", e il test live va eseguito in locale con `npm run test:live` sulle due macchine.

### 5.7 Smoke test degli installer (CI, ad ogni release)
- Installazione silenziosa del `.msi`/`.exe` su runner x64 e ARM64, avvio, verifica che la finestra si apra e che il setup rilevi correttamente l'architettura; disinstallazione pulita.
- Test dell'updater: installa la versione N-1, verifica che trovi e applichi la N (da un `latest.json` di staging).

### 5.8 Checklist manuale pre-release
Su PC ARM (sviluppo) e PC x64 di test: setup da zero senza dipendenze nel `PATH`, con dipendenze già presenti, transcript lungo (≥ 30 min) con Whisper GPU e CPU, download video/audio, aggiornamento automatico.

### 5.9 Copertura e qualità
- `cargo llvm-cov` + Vitest coverage; soglia minima per i moduli di logica pura (`transcript`, parsing, `deps`) all'80%.
- `clippy -D warnings`, `rustfmt`, `eslint`, `tsc --noEmit` in CI.

## 6. Spike iniziale (prima di tutto il resto)

1. `whisper-cli` ARM64 nativo sul PC di sviluppo: tempi con `base`/`small` su 10 min di audio; Vulkan su Adreno funziona ed è più veloce della CPU?
2. `whisper-cli` Vulkan su x64: fallback CPU automatico, formato e leggibilità del progress da stdout.
3. Disponibilità di binari ARM64 ufficiali per yt-dlp, Deno, ffmpeg.
4. Raccolta fixture reali (stdout/stderr di yt-dlp e whisper-cli, file VTT/json3) per i test 5.1–5.2.

## 7. Milestone

1. **M0 — Spike** (sezione 6) + scaffold Tauri/React/i18n + CI base (lint, unit, build x64/ARM64/Mac).
2. **M1 — Setup dipendenze** (rilevamento, download, update yt-dlp) + test.
3. **M2 — Transcript da sottotitoli YouTube** + export + copia + test.
4. **M3 — Whisper locale** (modelli, streaming, annulla, backend GPU/CPU) + test.
5. **M4 — Download** video/audio + test.
6. **M5 — E2E completi, updater, release pipeline, smoke test installer** → v1.0.0.
