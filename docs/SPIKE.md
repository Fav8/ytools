# Spike M0: risultati (2026-12-13)

Macchina: Snapdragon X Elite X1E80100 (12 core), Windows 11 ARM64, GPU Adreno X1-85.
Video di prova: 598 s, parlato in italiano, solo sottotitoli automatici.

## Binari disponibili (release ufficiali)

| Strumento | Versione | Windows x64 | Windows ARM64 | Note |
|---|---|---|---|---|
| yt-dlp | 2026.12.12 | `yt-dlp.exe` 23,7 MB | `yt-dlp_arm64.exe` 22,9 MB | Nativo ARM64 |
| Deno | 2.9.9 | zip 44 MB (exe 90 MB) | zip 42 MB (exe 88 MB) | Nativo ARM64 |
| ffmpeg (BtbN) | n8.1 LGPL | zip 171 MB | zip 119 MB (ffmpeg.exe 78 MB) | Pacchetto enorme, contiene ffplay/ffprobe inutili |
| whisper.cpp | b5907 | `whisper-bin-x64.zip` (CPU), BLAS, CUDA | `win-cpu-arm64`, `win-opencl-adreno-arm64` | **Nessuna build Vulkan ufficiale** |

**Nessun binario x64 da emulare**: su ARM tutto può girare nativo.

## Pipeline misurata (ARM64, nativo)

| Passo | Tempo |
|---|---|
| Metadati e sottotitoli via yt-dlp + Deno | ~5–9 s |
| Download solo audio (8,8 MB webm) | ~7 s |
| Conversione a WAV mono 16 kHz con ffmpeg | ~1 s |
| Whisper `base`, CPU, 8 thread | **58 s** (~10× il tempo reale) |
| Whisper `small`, CPU, 8 thread | **3 min 10 s** (~3× il tempo reale) |
| Whisper build OpenCL Adreno | **Crash** (segfault al caricamento del modello, base e small, con e senza flash attention) |

## Qualità (stesso passaggio)

- **Sottotitoli automatici YouTube**: in questo video sono ottimi, punteggiatura compresa. Il VTT ripete le righe (stile "rolling"), json3 è più pulito → **usare json3** come formato primario.
- **base**: errori evidenti ("il Luministe", "ugualianza").
- **small**: in genere migliore ("illuministe", "uguaglianza"), ma qualche errore grave isolato ("Tra dinti le tuoi francesi").

## Formato dell'output di whisper-cli

- **stdout**: un segmento per riga appena prodotto, `[HH:MM:SS.mmm --> HH:MM:SS.mmm]   testo` → streaming nella UI.
- **stderr**: avanzamento con `-pp`, righe `whisper_print_progress_callback: progress =  26%` (passi di ~4–5%), più i log di caricamento e i tempi.
- `-oj` produce anche un JSON completo a fine lavoro.

## Decisioni conseguenti

1. **ARM64: solo CPU** in v1. La build Adreno è instabile; la si rivaluta in seguito. `base` = ~1 min ogni 10 min di audio, `small` = ~3 min: valori accettabili.
2. **Ripiego GPU → CPU deve gestire anche i crash** (exit code ≠ 0 / segfault nei primi secondi), non solo "GPU assente". È uno scenario di test esplicito.
3. **x64: la build Vulkan va compilata da noi** in CI (whisper.cpp non la pubblica); la build CPU x64 ufficiale è il ripiego.
4. **Sottotitoli: formato json3** come primario, VTT come riserva (con deduplica delle righe ripetute).
5. **ffmpeg**: il pacchetto BtbN è troppo pesante per un download al primo avvio (119–171 MB). Opzioni da valutare in M1: build minimale compilata da noi (solo demuxer/decoder audio comuni, `pcm_s16le`, `libmp3lame`, mux MP4), oppure estrarre solo `ffmpeg.exe` dal pacchetto, conservandolo su disco (78 MB).
6. I tempi su x64 vanno misurati sul PC di test.
