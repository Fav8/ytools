//! YouTube link -> model -> audio -> 16 kHz WAV -> whisper-cli -> transcript.

use super::models::{self, ModelId};
use super::{Output, RunOptions, WhisperCli};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::process;
use crate::service::Services;
use crate::setup::download::DownloadError;
use crate::tools::Tool;
use crate::transcript::{Segment, Transcript, TranscriptSource};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    DownloadingModel,
    DownloadingAudio,
    Converting,
    Transcribing,
}

/// Progress of a Whisper transcription, streamed to the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WhisperEvent {
    Stage {
        stage: Stage,
    },
    Progress {
        stage: Stage,
        percent: f32,
    },
    Segment {
        segment: Segment,
    },
    Language {
        language: String,
    },
    /// The GPU build failed: retrying on the CPU.
    GpuFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperRequest {
    pub url: String,
    /// `None` = the model chosen in Settings.
    pub model: Option<ModelId>,
    /// `None` = auto-detect.
    pub language: Option<String>,
}

/// Where and how to download a model (overridable in tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSource {
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
}

pub type WhisperSink<'a> = &'a (dyn Fn(WhisperEvent) + Send + Sync);

/// Releases the "one Whisper job at a time" slot when dropped.
struct JobSlot<'a>(&'a Services);

impl Drop for JobSlot<'_> {
    fn drop(&mut self) {
        *self.0.whisper_job.lock().unwrap() = None;
    }
}

impl Services {
    pub fn model_source(&self, id: ModelId) -> ModelSource {
        if let Some(src) = self.model_overrides.as_ref().and_then(|m| m.get(&id)) {
            return src.clone();
        }
        let spec = id.spec();
        ModelSource {
            url: models::hf_url(&self.mirrors.huggingface, spec),
            sha256: spec.sha256.into(),
            size_bytes: spec.size_bytes,
        }
    }

    pub fn model_statuses(&self) -> Vec<models::ModelStatus> {
        models::CATALOG
            .iter()
            .map(|m| {
                let src = self.model_source(m.id);
                let installed = std::fs::metadata(models::model_path(&self.models_dir, m.id))
                    .is_ok_and(|md| md.len() == src.size_bytes);
                models::ModelStatus { id: m.id, size_bytes: src.size_bytes, installed }
            })
            .collect()
    }

    fn model_installed(&self, id: ModelId) -> bool {
        self.model_statuses().iter().any(|m| m.id == id && m.installed)
    }

    /// Downloads and verifies a model. `on_progress(downloaded, total)`.
    pub async fn download_model(
        &self,
        id: ModelId,
        on_progress: &(dyn Fn(u64, Option<u64>) + Send + Sync),
        cancel: &CancellationToken,
    ) -> AppResult<()> {
        let src = self.model_source(id);
        std::fs::create_dir_all(&self.models_dir)?;
        let target = models::model_path(&self.models_dir, id);
        let part = target.with_extension("bin.part");
        let sha = self.downloader.to_file(&src.url, &part, cancel, on_progress).await.map_err(|e| match e {
            DownloadError::Cancelled => AppError::new(ErrorCode::Cancelled, "cancelled"),
            DownloadError::Network(m) => AppError::new(ErrorCode::Network, "download failed").with_details(m),
            DownloadError::Http { status, url } => {
                AppError::new(ErrorCode::DownloadFailed, format!("HTTP {status}")).with_details(url)
            }
            DownloadError::Io(e) => e.into(),
        });
        let sha = match sha {
            Ok(s) => s,
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
        };
        if sha != src.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(AppError::new(ErrorCode::ChecksumMismatch, format!("{}: checksum mismatch", id.name()))
                .with_details(format!("expected {}\nactual   {sha}", src.sha256)));
        }
        std::fs::rename(&part, &target)?;
        Ok(())
    }

    pub fn delete_model(&self, id: ModelId) -> AppResult<()> {
        let path = models::model_path(&self.models_dir, id);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Cancels the running Whisper job, if any. Returns whether there was one.
    pub fn cancel_whisper(&self) -> bool {
        match self.whisper_job.lock().unwrap().as_ref() {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Runs the whole pipeline. Only one at a time: a second call fails with `Busy`.
    pub async fn transcribe_with_whisper(
        &self,
        req: &WhisperRequest,
        on_event: WhisperSink<'_>,
    ) -> AppResult<Transcript> {
        let cancel = {
            let mut slot = self.whisper_job.lock().unwrap();
            if slot.is_some() {
                return Err(AppError::new(ErrorCode::Busy, "a transcription is already running"));
            }
            let token = CancellationToken::new();
            *slot = Some(token.clone());
            token
        };
        let _slot = JobSlot(self);

        let url = crate::ytdlp::url::parse(&req.url)
            .ok_or_else(|| AppError::new(ErrorCode::InvalidUrl, format!("not a YouTube video link: {}", req.url)))?;
        let whisper_exe = self.locate_tool(Tool::WhisperCli).ok_or_else(|| {
            AppError::new(ErrorCode::ToolMissing, "whisper-cli not found").with_details(Tool::WhisperCli.id())
        })?;
        let ffmpeg = self
            .locate_tool(Tool::Ffmpeg)
            .ok_or_else(|| AppError::new(ErrorCode::ToolMissing, "ffmpeg not found").with_details(Tool::Ffmpeg.id()))?;
        let ytdlp = self.ytdlp()?;
        let model = req.model.unwrap_or(self.settings().whisper_model);

        // 1. Model.
        if !self.model_installed(model) {
            on_event(WhisperEvent::Stage { stage: Stage::DownloadingModel });
            self.download_model(
                model,
                &|done, total| {
                    if let Some(total) = total.filter(|t| *t > 0) {
                        let percent = done as f32 * 100.0 / total as f32;
                        on_event(WhisperEvent::Progress { stage: Stage::DownloadingModel, percent });
                    }
                },
                &cancel,
            )
            .await?;
        }

        let workdir = tempfile::Builder::new().prefix("ytools-whisper-").tempdir()?;

        // 2. Audio only.
        on_event(WhisperEvent::Stage { stage: Stage::DownloadingAudio });
        let audio = ytdlp
            .download_audio(&url.canonical(), workdir.path(), &cancel, |percent| {
                on_event(WhisperEvent::Progress { stage: Stage::DownloadingAudio, percent })
            })
            .await?;

        // 3. 16 kHz mono WAV.
        on_event(WhisperEvent::Stage { stage: Stage::Converting });
        let wav = workdir.path().join("audio16k.wav");
        convert_to_wav(&ffmpeg, &audio, &wav, &self.tool_env, &cancel).await?;

        // 4. Whisper, GPU first, CPU if the GPU build fails before producing anything.
        on_event(WhisperEvent::Stage { stage: Stage::Transcribing });
        let cli = WhisperCli { exe: whisper_exe, env: self.tool_env.clone() };
        let mut opts = RunOptions {
            model: models::model_path(&self.models_dir, model),
            language: req.language.clone(),
            threads: super::default_threads(),
            use_gpu: true,
        };
        let emit = |o: Output| match o {
            Output::Segment(segment) => on_event(WhisperEvent::Segment { segment }),
            Output::Progress(p) => on_event(WhisperEvent::Progress { stage: Stage::Transcribing, percent: p as f32 }),
            Output::Language(language) => on_event(WhisperEvent::Language { language }),
        };
        let mut produced = false;
        let first = cli
            .run(
                &wav,
                &opts,
                |o| {
                    produced |= matches!(o, Output::Segment(_));
                    emit(o)
                },
                &cancel,
            )
            .await;
        let result = match first {
            Err(e) if e.code == ErrorCode::ToolFailed && !produced => {
                on_event(WhisperEvent::GpuFallback);
                opts.use_gpu = false;
                cli.run(&wav, &opts, emit, &cancel).await?
            }
            other => other?,
        };

        Ok(Transcript::from_segments(
            TranscriptSource::Whisper { model: model.name().into() },
            result.language,
            result.segments,
        ))
    }
}

async fn convert_to_wav(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    cancel: &CancellationToken,
) -> AppResult<()> {
    let mut cmd = process::command(ffmpeg, env);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(input)
        .args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(output);
    let out = process::run(cmd, cancel).await.map_err(crate::ytdlp::map_process_error)?;
    if !out.success() || !output.is_file() {
        return Err(AppError::new(ErrorCode::ToolFailed, "ffmpeg could not convert the audio")
            .with_details(process::tail(&out.stderr, 10)));
    }
    Ok(())
}

/// Finds the file yt-dlp wrote for `-o <dir>/audio.%(ext)s`.
pub fn find_audio(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok().map(|e| e.path())).find(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.starts_with("audio.") && !name.ends_with(".part") && !name.ends_with(".ytdl")
    })
}
