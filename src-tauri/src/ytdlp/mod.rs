//! Wrapper around the yt-dlp executable.

pub mod errors;
pub mod info;
pub mod url;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::process::{self, Finished, ProcessError};
use crate::transcript::{self, Segment};
use info::{SubtitleTrack, VideoInfo};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct YtDlp {
    pub exe: PathBuf,
    /// JavaScript runtime required by yt-dlp to solve YouTube's challenges.
    pub deno: Option<PathBuf>,
    /// Directory containing ffmpeg.
    pub ffmpeg_dir: Option<PathBuf>,
    /// Extra environment variables (used by tests to drive the fake tool).
    pub env: Vec<(OsString, OsString)>,
}

impl YtDlp {
    pub(crate) fn command(&self) -> tokio::process::Command {
        let mut cmd = process::command(&self.exe, &self.env);
        cmd.args(["--ignore-config", "--no-playlist", "--encoding", "utf-8"]);
        if let Some(deno) = &self.deno {
            let mut arg = OsString::from("deno:");
            arg.push(deno);
            cmd.arg("--js-runtimes").arg(arg);
        }
        if let Some(dir) = &self.ffmpeg_dir {
            cmd.arg("--ffmpeg-location").arg(dir);
        }
        cmd
    }

    async fn run(&self, cmd: tokio::process::Command, cancel: &CancellationToken) -> AppResult<Finished> {
        let finished = process::run(cmd, cancel).await.map_err(map_process_error)?;
        if !finished.success() {
            let code = errors::classify(&finished.stderr);
            return Err(AppError::new(code, "yt-dlp failed").with_details(process::tail(&finished.stderr, 15)));
        }
        Ok(finished)
    }

    pub async fn info(&self, url: &str, cancel: &CancellationToken) -> AppResult<VideoInfo> {
        let mut cmd = self.command();
        cmd.args(["-J", "--skip-download", "--", url]);
        let out = self.run(cmd, cancel).await?;
        info::parse(&out.stdout).map_err(|e| AppError::new(ErrorCode::ToolFailed, e.to_string()))
    }

    /// Downloads one subtitle track (json3 preferred, VTT as fallback) and parses it.
    pub async fn subtitles(
        &self,
        url: &str,
        track: &SubtitleTrack,
        workdir: &Path,
        cancel: &CancellationToken,
    ) -> AppResult<Vec<Segment>> {
        let mut cmd = self.command();
        cmd.arg("--skip-download")
            .arg(if track.auto { "--write-auto-subs" } else { "--write-subs" })
            .args(["--sub-langs", &track.key, "--sub-format", "json3/vtt/best", "-o"])
            .arg(workdir.join("sub.%(ext)s"))
            .args(["--", url]);
        self.run(cmd, cancel).await?;

        let file = find_subtitle_file(workdir)?.ok_or_else(|| {
            AppError::new(ErrorCode::NoSubtitles, format!("yt-dlp did not write the '{}' subtitles", track.key))
        })?;
        let text = tokio::fs::read_to_string(&file).await?;
        let segments = match file.extension().and_then(|e| e.to_str()) {
            Some("json3") => {
                transcript::json3::parse(&text).map_err(|e| AppError::new(ErrorCode::ToolFailed, e.to_string()))?
            }
            _ => transcript::vtt::parse(&text),
        };
        if segments.is_empty() {
            return Err(AppError::new(ErrorCode::NoSubtitles, "the subtitle track is empty"));
        }
        Ok(segments)
    }
}

impl YtDlp {
    /// Downloads only the audio track into `workdir`; returns the file path.
    /// `on_percent` receives the download percentage.
    pub async fn download_audio(
        &self,
        url: &str,
        workdir: &Path,
        cancel: &CancellationToken,
        mut on_percent: impl FnMut(f32),
    ) -> AppResult<PathBuf> {
        let mut cmd = self.command();
        cmd.args(["-f", "bestaudio/best", "--newline", "--no-part", "-o"])
            .arg(workdir.join("audio.%(ext)s"))
            .args(["--", url]);
        let finished = process::run_streaming(cmd, cancel, |line| {
            if let process::StreamLine::Stdout(l) = line
                && let Some(p) = crate::whisper::parse::ytdlp_percent(&l)
            {
                on_percent(p);
            }
        })
        .await
        .map_err(map_process_error)?;
        if !finished.success() {
            let code = errors::classify(&finished.stderr);
            return Err(AppError::new(code, "yt-dlp failed").with_details(process::tail(&finished.stderr, 15)));
        }
        crate::whisper::pipeline::find_audio(workdir)
            .ok_or_else(|| AppError::new(ErrorCode::ToolFailed, "yt-dlp did not write the audio file"))
    }
}

fn find_subtitle_file(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with("sub.") && (name.ends_with(".json3") || name.ends_with(".vtt"))
        })
        .collect();
    // json3 first.
    found.sort_by_key(|p| !p.to_string_lossy().ends_with(".json3"));
    Ok(found.into_iter().next())
}

pub fn map_process_error(e: ProcessError) -> AppError {
    match e {
        ProcessError::Cancelled => AppError::new(ErrorCode::Cancelled, "cancelled"),
        ProcessError::Spawn { program, source } => {
            AppError::new(ErrorCode::ToolMissing, format!("could not start {program}")).with_details(source.to_string())
        }
        ProcessError::Io(e) => e.into(),
    }
}
