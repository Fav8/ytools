//! Application logic behind the Tauri commands, kept free of Tauri types so it can be tested
//! end-to-end against the fake tools.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::tools::{self, Tool, ToolLocation};
use crate::transcript::{Transcript, TranscriptSource};
use crate::ytdlp::{self, YtDlp, info::SubtitleTrack, info::VideoInfo};
use std::ffi::OsString;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default)]
pub struct Services {
    /// ytools' own tool directories, searched before the system PATH.
    pub bin_dirs: Vec<PathBuf>,
    /// Extra environment for spawned tools (tests only).
    pub tool_env: Vec<(OsString, OsString)>,
}

impl Services {
    pub fn tool_locations(&self) -> Vec<ToolLocation> {
        Tool::ALL.iter().map(|t| tools::locate(*t, &self.bin_dirs)).collect()
    }

    fn ytdlp(&self) -> AppResult<YtDlp> {
        let exe = tools::locate(Tool::YtDlp, &self.bin_dirs)
            .path
            .ok_or_else(|| AppError::new(ErrorCode::ToolMissing, "yt-dlp not found"))?;
        let deno = tools::locate(Tool::Deno, &self.bin_dirs).path;
        let ffmpeg_dir = tools::locate(Tool::Ffmpeg, &self.bin_dirs).path.and_then(|p| p.parent().map(PathBuf::from));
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
