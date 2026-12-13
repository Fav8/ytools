//! Locating the external tools (yt-dlp, Deno, ffmpeg, whisper-cli).
//!
//! Search order: the app's own `bin` directory (and any directory in `YTOOLS_BIN_DIR`), then the
//! system `PATH`. Download, version checks and updates come with the first-run setup (M1).

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    YtDlp,
    Deno,
    Ffmpeg,
    WhisperCli,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::YtDlp, Tool::Deno, Tool::Ffmpeg, Tool::WhisperCli];

    pub fn exe_name(self) -> String {
        let base = match self {
            Tool::YtDlp => "yt-dlp",
            Tool::Deno => "deno",
            Tool::Ffmpeg => "ffmpeg",
            Tool::WhisperCli => "whisper-cli",
        };
        format!("{base}{}", std::env::consts::EXE_SUFFIX)
    }

    /// Path inside a ytools `bin` directory. whisper-cli lives in its own folder because it
    /// ships with several DLLs.
    pub fn relative_path(self) -> PathBuf {
        match self {
            Tool::WhisperCli => Path::new("whisper").join(self.exe_name()),
            _ => PathBuf::from(self.exe_name()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLocation {
    pub tool: Tool,
    pub path: Option<PathBuf>,
    /// `true` if found in one of ytools' own directories, `false` if found on the system PATH.
    pub internal: bool,
}

/// Directories searched before the system PATH.
pub fn search_dirs(app_bin_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        std::env::var_os("YTOOLS_BIN_DIR").map(|v| std::env::split_paths(&v).collect()).unwrap_or_default();
    dirs.extend(app_bin_dir);
    dirs
}

pub fn locate(tool: Tool, dirs: &[PathBuf]) -> ToolLocation {
    locate_with(tool, dirs, |name| which::which(name).ok())
}

fn locate_with(tool: Tool, dirs: &[PathBuf], on_path: impl Fn(&str) -> Option<PathBuf>) -> ToolLocation {
    for dir in dirs {
        let candidate = dir.join(tool.relative_path());
        if candidate.is_file() {
            return ToolLocation { tool, path: Some(candidate), internal: true };
        }
    }
    ToolLocation { tool, path: on_path(&tool.exe_name()), internal: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_internal_dirs_over_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(Tool::YtDlp.exe_name()), b"").unwrap();
        let loc = locate_with(Tool::YtDlp, &[dir.path().to_path_buf()], |_| Some("C:/system/yt-dlp.exe".into()));
        assert!(loc.internal);
        assert_eq!(loc.path.unwrap(), dir.path().join(Tool::YtDlp.exe_name()));
    }

    #[test]
    fn falls_back_to_path() {
        let dir = tempfile::tempdir().unwrap();
        let loc = locate_with(Tool::Deno, &[dir.path().to_path_buf()], |name| {
            assert!(name.starts_with("deno"));
            Some("C:/system/deno.exe".into())
        });
        assert!(!loc.internal);
        assert_eq!(loc.path, Some(PathBuf::from("C:/system/deno.exe")));
    }

    #[test]
    fn whisper_lives_in_its_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("whisper")).unwrap();
        std::fs::write(dir.path().join("whisper").join(Tool::WhisperCli.exe_name()), b"").unwrap();
        let loc = locate_with(Tool::WhisperCli, &[dir.path().to_path_buf()], |_| None);
        assert!(loc.internal);
    }

    #[test]
    fn missing_everywhere() {
        let loc = locate_with(Tool::Ffmpeg, &[], |_| None);
        assert_eq!(loc.path, None);
    }
}
