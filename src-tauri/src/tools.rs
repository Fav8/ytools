//! Locating the external tools (yt-dlp, Deno, ffmpeg, whisper-cli).
//!
//! ytools' own `bin` directory (plus any directory in `YTOOLS_BIN_DIR`) always wins. The system
//! `PATH` is used only for tools where a system copy is acceptable (Deno, ffmpeg) and only if the
//! user has not chosen "always use the bundled versions". yt-dlp is always ours because it must be
//! kept up to date, and whisper-cli because we need a specific build.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    YtDlp,
    Deno,
    Ffmpeg,
    WhisperCli,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::YtDlp, Tool::Deno, Tool::Ffmpeg, Tool::WhisperCli];

    pub fn id(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::Deno => "deno",
            Tool::Ffmpeg => "ffmpeg",
            Tool::WhisperCli => "whisper-cli",
        }
    }

    pub fn exe_name(self) -> String {
        format!("{}{}", self.id(), std::env::consts::EXE_SUFFIX)
    }

    /// Folder inside a ytools `bin` directory ("" = the bin directory itself). ffmpeg and
    /// whisper-cli ship with DLLs, so they get their own folder.
    pub fn install_dir(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::WhisperCli => "whisper",
            Tool::YtDlp | Tool::Deno => "",
        }
    }

    pub fn relative_path(self) -> PathBuf {
        Path::new(self.install_dir()).join(self.exe_name())
    }

    /// Whether a copy found on the system PATH may be used.
    pub fn system_allowed(self) -> bool {
        matches!(self, Tool::Deno | Tool::Ffmpeg)
    }

    /// Needed for the core feature (transcript from YouTube subtitles).
    pub fn required(self) -> bool {
        matches!(self, Tool::YtDlp | Tool::Deno)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// In one of ytools' own directories.
    Internal,
    /// On the system PATH.
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLocation {
    pub tool: Tool,
    pub path: PathBuf,
    pub origin: Origin,
}

/// Directories searched before the system PATH: `YTOOLS_BIN_DIR` (dev/tests) then the app's own.
pub fn search_dirs(app_bin_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        std::env::var_os("YTOOLS_BIN_DIR").map(|v| std::env::split_paths(&v).collect()).unwrap_or_default();
    dirs.extend(app_bin_dir);
    dirs
}

pub fn locate(tool: Tool, dirs: &[PathBuf], allow_system: bool) -> Option<ToolLocation> {
    locate_with(tool, dirs, allow_system, |name| which::which(name).ok())
}

pub fn locate_internal(tool: Tool, dirs: &[PathBuf]) -> Option<ToolLocation> {
    locate_with(tool, dirs, false, |_| None)
}

fn locate_with(
    tool: Tool,
    dirs: &[PathBuf],
    allow_system: bool,
    on_path: impl Fn(&str) -> Option<PathBuf>,
) -> Option<ToolLocation> {
    for dir in dirs {
        let candidate = dir.join(tool.relative_path());
        if candidate.is_file() {
            return Some(ToolLocation { tool, path: candidate, origin: Origin::Internal });
        }
    }
    if allow_system && tool.system_allowed() {
        return on_path(&tool.exe_name()).map(|path| ToolLocation { tool, path, origin: Origin::System });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(dir: &Path, tool: Tool) {
        let p = dir.join(tool.relative_path());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"").unwrap();
    }

    #[test]
    fn prefers_internal_dirs_over_path() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), Tool::Deno);
        let loc =
            locate_with(Tool::Deno, &[dir.path().to_path_buf()], true, |_| Some("C:/system/deno.exe".into())).unwrap();
        assert_eq!(loc.origin, Origin::Internal);
        assert_eq!(loc.path, dir.path().join(Tool::Deno.exe_name()));
    }

    #[test]
    fn falls_back_to_path_for_deno_and_ffmpeg() {
        for tool in [Tool::Deno, Tool::Ffmpeg] {
            let loc = locate_with(tool, &[], true, |name| {
                assert!(name.starts_with(tool.id()));
                Some(format!("C:/system/{name}").into())
            })
            .unwrap();
            assert_eq!(loc.origin, Origin::System);
        }
    }

    #[test]
    fn never_uses_system_yt_dlp_or_whisper() {
        for tool in [Tool::YtDlp, Tool::WhisperCli] {
            assert_eq!(locate_with(tool, &[], true, |_| Some("C:/system/x.exe".into())), None);
        }
    }

    #[test]
    fn system_lookup_can_be_disabled() {
        assert_eq!(locate_with(Tool::Ffmpeg, &[], false, |_| Some("C:/system/ffmpeg.exe".into())), None);
    }

    #[test]
    fn ffmpeg_and_whisper_live_in_their_own_folders() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), Tool::WhisperCli);
        install(dir.path(), Tool::Ffmpeg);
        let dirs = [dir.path().to_path_buf()];
        assert!(
            locate_internal(Tool::WhisperCli, &dirs)
                .unwrap()
                .path
                .ends_with(Path::new("whisper").join(Tool::WhisperCli.exe_name()))
        );
        assert!(
            locate_internal(Tool::Ffmpeg, &dirs)
                .unwrap()
                .path
                .ends_with(Path::new("ffmpeg").join(Tool::Ffmpeg.exe_name()))
        );
    }

    #[test]
    fn missing_everywhere() {
        assert_eq!(locate_with(Tool::Ffmpeg, &[], true, |_| None), None);
    }
}
