//! Local transcription with whisper.cpp's `whisper-cli`.

pub mod models;
pub mod parse;
pub mod pipeline;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::process::{self, StreamLine};
use crate::transcript::Segment;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct WhisperCli {
    pub exe: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOptions {
    pub model: PathBuf,
    /// ISO code, or `None` for auto-detection.
    pub language: Option<String>,
    pub threads: usize,
    pub use_gpu: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    Segment(Segment),
    Progress(u8),
    Language(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub segments: Vec<Segment>,
    pub language: Option<String>,
}

/// Threads for whisper: all cores but one (keeps the UI responsive), at most 8 (no gain beyond).
pub fn default_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get().saturating_sub(1)).unwrap_or(4).clamp(1, 8)
}

impl WhisperCli {
    pub fn args(wav: &Path, opts: &RunOptions) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec![
            "-m".into(),
            opts.model.clone().into_os_string(),
            "-f".into(),
            wav.as_os_str().to_owned(),
            "-l".into(),
            opts.language.clone().unwrap_or_else(|| "auto".into()).into(),
            "-t".into(),
            opts.threads.to_string().into(),
            "-pp".into(),
        ];
        if !opts.use_gpu {
            args.push("-ng".into());
        }
        args
    }

    pub async fn run(
        &self,
        wav: &Path,
        opts: &RunOptions,
        mut on_output: impl FnMut(Output),
        cancel: &CancellationToken,
    ) -> AppResult<RunResult> {
        let mut cmd = process::command(&self.exe, &self.env);
        cmd.args(Self::args(wav, opts));
        let mut segments = Vec::new();
        let mut language = opts.language.clone();
        let finished = process::run_streaming(cmd, cancel, |line| match line {
            StreamLine::Stdout(l) => {
                if let Some(s) = parse::segment(&l) {
                    segments.push(s.clone());
                    on_output(Output::Segment(s));
                }
            }
            StreamLine::Stderr(l) => {
                if let Some(p) = parse::progress(&l) {
                    on_output(Output::Progress(p));
                } else if let Some(lang) = parse::detected_language(&l) {
                    language = Some(lang.clone());
                    on_output(Output::Language(lang));
                }
            }
        })
        .await
        .map_err(crate::ytdlp::map_process_error)?;

        if !finished.success() {
            return Err(AppError::new(
                ErrorCode::ToolFailed,
                format!("whisper-cli failed (exit code {:?})", finished.code),
            )
            .with_details(process::tail(&finished.stderr, 15)));
        }
        Ok(RunResult { segments, language })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_arguments() {
        let opts = RunOptions { model: "m.bin".into(), language: None, threads: 6, use_gpu: true };
        let args: Vec<String> =
            WhisperCli::args(Path::new("a.wav"), &opts).into_iter().map(|a| a.into_string().unwrap()).collect();
        assert_eq!(args, ["-m", "m.bin", "-f", "a.wav", "-l", "auto", "-t", "6", "-pp"]);

        let cpu = RunOptions { language: Some("it".into()), use_gpu: false, ..opts };
        let args: Vec<String> =
            WhisperCli::args(Path::new("a.wav"), &cpu).into_iter().map(|a| a.into_string().unwrap()).collect();
        assert!(args.windows(2).any(|w| w == ["-l", "it"]));
        assert_eq!(args.last().unwrap(), "-ng");
    }

    #[test]
    fn threads_are_bounded() {
        let t = default_threads();
        assert!((1..=8).contains(&t));
    }
}
