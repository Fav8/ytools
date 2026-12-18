//! Where each tool is downloaded from, per platform, and how it is verified and unpacked.
//!
//! Pinned versions carry their SHA-256 here; "latest" downloads are verified against the
//! checksum file published in the same release.

use super::platform::Platform;
use crate::tools::Tool;

pub const DENO_VERSION: &str = "2.9.9";
pub const WHISPER_CPP_VERSION: &str = "b5907";
pub const FFMPEG_SERIES: &str = "8.1";

/// Base URLs, overridable in tests.
#[derive(Debug, Clone)]
pub struct Mirrors {
    pub github: String,
    pub huggingface: String,
}

impl Default for Mirrors {
    fn default() -> Self {
        Self { github: "https://github.com".into(), huggingface: "https://huggingface.co".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checksum {
    Sha256(String),
    /// A `<hex>  <file name>` list (sha256sum format) published next to the asset.
    SumsFile {
        url: String,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// The download is the executable itself.
    Exe,
    /// A zip: take the files directly inside `dir` (a folder name anywhere in the archive, or ""
    /// for the root) whose name matches one of `keep` (exact name, or `*.ext`).
    Zip { dir: &'static str, keep: &'static [&'static str] },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    pub checksum: Checksum,
    pub payload: Payload,
    /// Known version for pinned downloads.
    pub version: Option<String>,
}

pub fn source(tool: Tool, platform: Platform, m: &Mirrors) -> Option<Source> {
    let gh = m.github.trim_end_matches('/');
    match tool {
        Tool::YtDlp => {
            let asset = match platform {
                Platform::WindowsX64 => "yt-dlp.exe",
                Platform::WindowsArm64 => "yt-dlp_arm64.exe",
                Platform::MacArm64 => "yt-dlp_macos",
                Platform::Unsupported => return None,
            };
            let base = format!("{gh}/yt-dlp/yt-dlp/releases/latest/download");
            Some(Source {
                url: format!("{base}/{asset}"),
                checksum: Checksum::SumsFile { url: format!("{base}/SHA2-256SUMS"), name: asset.into() },
                payload: Payload::Exe,
                version: None,
            })
        }
        Tool::Deno => {
            let (triple, sha) = match platform {
                Platform::WindowsX64 => {
                    ("x86_64-pc-windows-msvc", "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade")
                }
                Platform::WindowsArm64 => {
                    ("aarch64-pc-windows-msvc", "ff26a561821d20dde72a982a69d5db2dfc70cec75abdfdf620666f4f076d9d41")
                }
                Platform::MacArm64 => {
                    ("aarch64-apple-darwin", "09a92f9c78ae8f6215631156dd5585f038aa81f9e20d185d6f8a7dcfe925e17f")
                }
                Platform::Unsupported => return None,
            };
            Some(Source {
                url: format!("{gh}/denoland/deno/releases/download/v{DENO_VERSION}/deno-{triple}.zip"),
                checksum: Checksum::Sha256(sha.into()),
                payload: Payload::Zip { dir: "", keep: &["deno", "deno.exe"] },
                version: Some(DENO_VERSION.into()),
            })
        }
        Tool::Ffmpeg => {
            let arch = match platform {
                Platform::WindowsX64 => "win64",
                Platform::WindowsArm64 => "winarm64",
                // No trustworthy prebuilt with checksums yet: macOS users need a system ffmpeg.
                Platform::MacArm64 | Platform::Unsupported => return None,
            };
            let base = format!("{gh}/BtbN/FFmpeg-Builds/releases/download/latest");
            let asset = format!("ffmpeg-n{FFMPEG_SERIES}-latest-{arch}-lgpl-shared-{FFMPEG_SERIES}.zip");
            Some(Source {
                url: format!("{base}/{asset}"),
                checksum: Checksum::SumsFile { url: format!("{base}/checksums.sha256"), name: asset },
                payload: Payload::Zip { dir: "bin", keep: &["ffmpeg.exe", "*.dll"] },
                version: None,
            })
        }
        Tool::WhisperCli => {
            let (asset, sha) = match platform {
                Platform::WindowsX64 => {
                    ("whisper-bin-x64.zip", "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b")
                }
                Platform::WindowsArm64 => (
                    "whisper-bin-win-cpu-arm64.zip",
                    "4e522946827dcbc517d3cd7ee8d6cfe760e8143076924ac8513622694aa3ccfd",
                ),
                // whisper.cpp publishes no macOS CLI build: we will build our own (M3/M5).
                Platform::MacArm64 | Platform::Unsupported => return None,
            };
            Some(Source {
                url: format!("{gh}/ggml-org/whisper.cpp/releases/download/{WHISPER_CPP_VERSION}/{asset}"),
                checksum: Checksum::Sha256(sha.into()),
                payload: Payload::Zip { dir: "Release", keep: &["whisper-cli.exe", "*.dll"] },
                version: Some(WHISPER_CPP_VERSION.into()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_windows_platform_has_every_tool() {
        for platform in [Platform::WindowsX64, Platform::WindowsArm64] {
            for tool in Tool::ALL {
                let s = source(tool, platform, &Mirrors::default()).unwrap_or_else(|| panic!("{tool:?} {platform:?}"));
                assert!(s.url.starts_with("https://github.com/"));
                if let Checksum::Sha256(h) = &s.checksum {
                    assert_eq!(h.len(), 64);
                    assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
                }
            }
        }
    }

    #[test]
    fn arm64_gets_native_builds() {
        let m = Mirrors::default();
        assert!(source(Tool::YtDlp, Platform::WindowsArm64, &m).unwrap().url.ends_with("yt-dlp_arm64.exe"));
        assert!(source(Tool::Deno, Platform::WindowsArm64, &m).unwrap().url.contains("aarch64-pc-windows-msvc"));
        assert!(source(Tool::Ffmpeg, Platform::WindowsArm64, &m).unwrap().url.contains("winarm64"));
        assert!(source(Tool::WhisperCli, Platform::WindowsArm64, &m).unwrap().url.contains("arm64"));
    }

    #[test]
    fn mac_has_only_ytdlp_and_deno_for_now() {
        let m = Mirrors::default();
        assert!(source(Tool::YtDlp, Platform::MacArm64, &m).is_some());
        assert!(source(Tool::Deno, Platform::MacArm64, &m).is_some());
        assert!(source(Tool::Ffmpeg, Platform::MacArm64, &m).is_none());
        assert!(source(Tool::WhisperCli, Platform::MacArm64, &m).is_none());
    }

    #[test]
    fn mirrors_are_honored() {
        let m = Mirrors { github: "http://127.0.0.1:9999/".into(), ..Mirrors::default() };
        let s = source(Tool::YtDlp, Platform::WindowsX64, &m).unwrap();
        assert_eq!(s.url, "http://127.0.0.1:9999/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe");
        assert_eq!(
            s.checksum,
            Checksum::SumsFile {
                url: "http://127.0.0.1:9999/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS".into(),
                name: "yt-dlp.exe".into()
            }
        );
    }
}
