//! Asking a tool for its version and deciding whether it is usable.

use crate::process;
use crate::tools::Tool;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Minimum Deno major version required by yt-dlp's JavaScript challenge solver.
pub const DENO_MIN_MAJOR: u64 = 2;

const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

fn version_args(tool: Tool) -> Option<&'static [&'static str]> {
    match tool {
        Tool::YtDlp | Tool::Deno => Some(&["--version"]),
        Tool::Ffmpeg => Some(&["-hide_banner", "-version"]),
        // whisper-cli has no version flag: we rely on our own install record.
        Tool::WhisperCli => None,
    }
}

pub fn parse_version(tool: Tool, output: &str) -> Option<String> {
    let first = output.lines().map(str::trim).find(|l| !l.is_empty())?;
    match tool {
        // "2026.12.12"
        Tool::YtDlp => first.split_whitespace().next().map(str::to_string),
        // "deno 2.9.9 (stable, release, aarch64-pc-windows-msvc)"
        Tool::Deno => first.strip_prefix("deno ")?.split_whitespace().next().map(str::to_string),
        // "ffmpeg version n8.1-11-gabc Copyright (c) ..." / "ffmpeg version 7.1.1-full_build-www.gyan.dev ..."
        Tool::Ffmpeg => first.strip_prefix("ffmpeg version ")?.split_whitespace().next().map(str::to_string),
        Tool::WhisperCli => None,
    }
}

pub fn is_compatible(tool: Tool, version: &str) -> bool {
    match tool {
        Tool::Deno => {
            version.split('.').next().and_then(|m| m.parse::<u64>().ok()).is_some_and(|major| major >= DENO_MIN_MAJOR)
        }
        _ => true,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// Ran fine; version when it could be read.
    Works(Option<String>),
    /// Exists but does not run (crash, timeout, unparseable output).
    Broken(String),
}

/// Runs the tool's version command. Tools without one are assumed to work if the file exists.
pub async fn probe(tool: Tool, path: &Path, env: &[(OsString, OsString)]) -> Probe {
    let Some(args) = version_args(tool) else {
        return if path.is_file() { Probe::Works(None) } else { Probe::Broken("file not found".into()) };
    };
    let mut cmd = process::command(path, env);
    cmd.args(args);
    let cancel = CancellationToken::new();
    match tokio::time::timeout(PROBE_TIMEOUT, process::run(cmd, &cancel)).await {
        Err(_) => {
            cancel.cancel();
            Probe::Broken("timed out".into())
        }
        Ok(Err(e)) => Probe::Broken(e.to_string()),
        Ok(Ok(out)) if !out.success() => {
            Probe::Broken(format!("exit code {:?}: {}", out.code, process::tail(&out.stderr, 3)))
        }
        Ok(Ok(out)) => match parse_version(tool, &out.stdout) {
            Some(v) => Probe::Works(Some(v)),
            None => Probe::Broken(format!("unexpected output: {}", process::tail(&out.stdout, 2))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_version_outputs() {
        assert_eq!(parse_version(Tool::YtDlp, "2026.12.12\n").as_deref(), Some("2026.12.12"));
        assert_eq!(
            parse_version(
                Tool::Deno,
                "deno 2.9.9 (stable, release, aarch64-pc-windows-msvc)\nv8 14.0\ntypescript 5.9\n"
            )
            .as_deref(),
            Some("2.9.9")
        );
        assert_eq!(
            parse_version(Tool::Ffmpeg, "ffmpeg version n8.1-11-g1234 Copyright (c) 2000-2026 the FFmpeg developers\n")
                .as_deref(),
            Some("n8.1-11-g1234")
        );
        assert_eq!(
            parse_version(Tool::Ffmpeg, "ffmpeg version 7.1.1-full_build-www.gyan.dev Copyright").as_deref(),
            Some("7.1.1-full_build-www.gyan.dev")
        );
    }

    #[test]
    fn rejects_unexpected_outputs() {
        assert_eq!(parse_version(Tool::Deno, "node v24.0.0"), None);
        assert_eq!(parse_version(Tool::Ffmpeg, ""), None);
    }

    #[test]
    fn deno_needs_major_2() {
        assert!(is_compatible(Tool::Deno, "2.0.0"));
        assert!(is_compatible(Tool::Deno, "2.9.9"));
        assert!(is_compatible(Tool::Deno, "3.1.0"));
        assert!(!is_compatible(Tool::Deno, "1.46.3"));
        assert!(!is_compatible(Tool::Deno, "garbage"));
        assert!(is_compatible(Tool::Ffmpeg, "4.4"));
    }
}
