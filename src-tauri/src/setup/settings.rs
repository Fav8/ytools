//! User settings and install records persisted as small JSON files.

use crate::whisper::models::{DEFAULT_MODEL, ModelId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Use Deno/ffmpeg found on the system PATH when compatible.
    pub allow_system_tools: bool,
    /// Unix time of the last yt-dlp update check.
    pub last_ytdlp_check: Option<u64>,
    /// Model used for local transcription.
    pub whisper_model: ModelId,
    /// Where downloads are saved (`None` = the system Downloads folder).
    pub download_dir: Option<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self { allow_system_tools: true, last_ytdlp_check: None, whisper_model: DEFAULT_MODEL, download_dir: None }
    }
}

/// What ytools installed in its `bin` directory (`installed.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRecord {
    pub tools: BTreeMap<String, InstalledTool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledTool {
    pub version: Option<String>,
    /// SHA-256 of the downloaded file (used to detect yt-dlp updates).
    pub sha256: String,
    pub source_url: String,
}

/// Reads a JSON file, falling back to the default on a missing or corrupt file.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Writes atomically (temp file + rename) so a crash never leaves a half-written file.
pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(load::<AppSettings>(&path), AppSettings::default());

        let s = AppSettings {
            allow_system_tools: false,
            last_ytdlp_check: Some(42),
            whisper_model: ModelId::Base,
            download_dir: Some(PathBuf::from("D:/Video")),
        };
        save(&path, &s).unwrap();
        assert_eq!(load::<AppSettings>(&path), s);
    }

    #[test]
    fn corrupt_or_partial_files_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(load::<AppSettings>(&path), AppSettings::default());
        // Unknown and missing fields are tolerated (forward/backward compatibility).
        std::fs::write(&path, r#"{"allowSystemTools": false, "futureField": 1}"#).unwrap();
        assert_eq!(load::<AppSettings>(&path), AppSettings { allow_system_tools: false, ..AppSettings::default() });
    }
}
