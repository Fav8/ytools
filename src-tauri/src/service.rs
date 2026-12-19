//! Application logic behind the Tauri commands, kept free of Tauri types so it can be tested
//! end-to-end against the fake tools.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::setup::download::Downloader;
use crate::setup::manifest::Mirrors;
use crate::setup::manifest::{self, Source};
use crate::setup::platform::Platform;
use crate::setup::settings::{self, AppSettings};
use crate::tools::{self, Tool};
use crate::transcript::{Transcript, TranscriptSource};
use crate::whisper::models::ModelId;
use crate::whisper::pipeline::ModelSource;
use crate::ytdlp::{self, YtDlp, info::SubtitleTrack, info::VideoInfo};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct Services {
    /// ytools' own `bin` directory, where the setup installs tools.
    pub install_dir: PathBuf,
    /// Extra directories searched first (`YTOOLS_BIN_DIR`, for development).
    pub extra_dirs: Vec<PathBuf>,
    /// Extra environment for spawned tools.
    pub tool_env: Vec<(OsString, OsString)>,
    pub mirrors: Mirrors,
    pub platform: Platform,
    pub downloader: Downloader,
    /// Where Whisper models are stored.
    pub models_dir: PathBuf,
    /// Replaces the Hugging Face model downloads (tests only).
    pub model_overrides: Option<HashMap<ModelId, ModelSource>>,
    /// Cancellation handle of the running Whisper job (at most one).
    pub(crate) whisper_job: Arc<Mutex<Option<CancellationToken>>>,
    /// Cancellation handle of the running download (at most one).
    pub(crate) download_job: Arc<Mutex<Option<CancellationToken>>>,
    /// The system Downloads folder, used until the user chooses another one.
    pub default_download_dir: Option<PathBuf>,
    /// Replaces the built-in download sources (tests only).
    pub source_overrides: Option<HashMap<Tool, Source>>,
    /// Replaces the system PATH used to find system tools (tests only).
    pub system_path: Option<OsString>,
    /// Where settings are persisted (`None` = memory only).
    pub settings_path: Option<PathBuf>,
    settings: Arc<Mutex<AppSettings>>,
    pub(crate) install_lock: Arc<tokio::sync::Mutex<()>>,
}

impl Services {
    pub fn new(install_dir: PathBuf, settings_path: Option<PathBuf>) -> Self {
        let settings = settings_path.as_deref().map(settings::load).unwrap_or_default();
        let models_dir = install_dir.parent().map(|p| p.join("models")).unwrap_or_else(|| PathBuf::from("models"));
        Self {
            models_dir,
            model_overrides: None,
            whisper_job: Arc::default(),
            download_job: Arc::default(),
            default_download_dir: None,
            install_dir,
            extra_dirs: tools::search_dirs(None),
            tool_env: Vec::new(),
            mirrors: Mirrors::default(),
            platform: Platform::current(),
            downloader: Downloader::default(),
            source_overrides: None,
            system_path: None,
            settings_path,
            settings: Arc::new(Mutex::new(settings)),
            install_lock: Arc::default(),
        }
    }

    /// Isolated services for tests: only `install_dir` is searched, never the system PATH.
    pub fn isolated(install_dir: PathBuf) -> Self {
        let s = Self { extra_dirs: Vec::new(), ..Self::new(install_dir, None) };
        s.settings.lock().unwrap().allow_system_tools = false;
        s
    }

    /// Lets the tools find DLLs in `dir`, after the system ones. Ignored if it does not exist.
    pub fn add_library_dir(&mut self, dir: &Path) {
        if !dir.is_dir() {
            return;
        }
        let system = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::env::split_paths(&system).chain([dir.to_path_buf()]);
        if let Ok(path) = std::env::join_paths(dirs) {
            self.tool_env.push(("PATH".into(), path));
        }
    }

    /// Whether a transcription or a download is running.
    pub fn is_busy(&self) -> bool {
        self.whisper_job.lock().unwrap().is_some() || self.download_job.lock().unwrap().is_some()
    }

    pub fn bin_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.extra_dirs.clone();
        dirs.push(self.install_dir.clone());
        dirs
    }

    pub fn settings(&self) -> AppSettings {
        self.settings.lock().unwrap().clone()
    }

    pub fn allow_system(&self) -> bool {
        self.settings.lock().unwrap().allow_system_tools
    }

    pub fn update_settings(&self, f: impl FnOnce(&mut AppSettings)) -> AppResult<AppSettings> {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        if let Some(path) = &self.settings_path {
            settings::save(path, &*s)?;
        }
        Ok(s.clone())
    }

    /// Where to download `tool` from on this platform.
    pub fn source(&self, tool: Tool) -> Option<Source> {
        match &self.source_overrides {
            Some(map) => map.get(&tool).cloned(),
            None => manifest::source(tool, self.platform, &self.mirrors),
        }
    }

    /// A copy of `tool` on the system PATH, if system tools are allowed for it.
    pub fn system_tool(&self, tool: Tool) -> Option<PathBuf> {
        if !self.allow_system() || !tool.system_allowed() {
            return None;
        }
        match &self.system_path {
            Some(path) => which::which_in(tool.exe_name(), Some(path), ".").ok(),
            None => which::which(tool.exe_name()).ok(),
        }
    }

    pub(crate) fn locate_tool(&self, tool: Tool) -> Option<PathBuf> {
        tools::locate_internal(tool, &self.bin_dirs()).map(|l| l.path).or_else(|| self.system_tool(tool))
    }

    pub(crate) fn ytdlp(&self) -> AppResult<YtDlp> {
        let exe =
            self.locate_tool(Tool::YtDlp).ok_or_else(|| AppError::new(ErrorCode::ToolMissing, "yt-dlp not found"))?;
        let deno = self.locate_tool(Tool::Deno);
        let ffmpeg_dir = self.locate_tool(Tool::Ffmpeg).and_then(|p| p.parent().map(PathBuf::from));
        Ok(YtDlp { exe, deno, ffmpeg_dir, env: self.tool_env.clone() })
    }

    pub async fn video_info(&self, input: &str, cancel: &CancellationToken) -> AppResult<VideoInfo> {
        let url = parse_url(input)?;
        self.ytdlp()?.info(&url.canonical(), cancel).await
    }

    pub async fn youtube_transcript(
        &self,
        input: &str,
        track: &SubtitleTrack,
        cancel: &CancellationToken,
    ) -> AppResult<Transcript> {
        let url = parse_url(input)?;
        let workdir = tempfile::Builder::new().prefix("ytools-subs-").tempdir()?;
        let segments = self.ytdlp()?.subtitles(&url.canonical(), track, workdir.path(), cancel).await?;
        let source = if track.auto {
            TranscriptSource::YoutubeAuto { lang: track.lang.clone() }
        } else {
            TranscriptSource::YoutubeManual { lang: track.lang.clone() }
        };
        Ok(Transcript::from_segments(source, Some(track.lang.clone()), segments))
        // `workdir` is removed here, whatever happened above.
    }
}

fn parse_url(input: &str) -> AppResult<ytdlp::url::YoutubeUrl> {
    ytdlp::url::parse(input)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidUrl, format!("not a YouTube video link: {input}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_dir_goes_after_the_system_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Services::isolated(dir.path().join("bin"));
        s.add_library_dir(&dir.path().join("missing"));
        assert!(s.tool_env.is_empty());
        s.add_library_dir(dir.path());
        let (key, value) = &s.tool_env[0];
        assert_eq!(key, "PATH");
        let dirs: Vec<PathBuf> = std::env::split_paths(value).collect();
        assert_eq!(dirs.last().unwrap(), dir.path());
        assert!(dirs.len() > 1, "the system PATH is kept");
    }

    #[test]
    fn busy_while_a_job_runs() {
        let s = Services::isolated("bin".into());
        assert!(!s.is_busy());
        *s.download_job.lock().unwrap() = Some(CancellationToken::new());
        assert!(s.is_busy());
        *s.download_job.lock().unwrap() = None;
        *s.whisper_job.lock().unwrap() = Some(CancellationToken::new());
        assert!(s.is_busy());
    }
}
