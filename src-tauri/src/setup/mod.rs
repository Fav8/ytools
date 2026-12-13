//! First-run setup: find, download, verify and update the external tools.

pub mod archive;
pub mod checksum;
pub mod detect;
pub mod download;
pub mod manifest;
pub mod platform;
pub mod settings;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::service::Services;
use crate::tools::{self, Origin, Tool};
use detect::Probe;
use download::DownloadError;
use futures_util::future::join_all;
use manifest::{Checksum, Payload};
use serde::Serialize;
use settings::{InstallRecord, InstalledTool};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

/// How often yt-dlp is checked for updates automatically.
pub const YTDLP_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolState {
    Ready,
    /// Not usable yet, but ytools can install it.
    Missing,
    /// Not usable and ytools cannot install it on this platform.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub tool: Tool,
    pub state: ToolState,
    pub origin: Option<Origin>,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub required: bool,
    pub installable: bool,
    /// Why a found copy is not used (too old, broken...).
    pub problem: Option<String>,
}

/// Progress of an installation, streamed to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SetupEvent {
    Started { tool: Tool },
    Progress { tool: Tool, downloaded: u64, total: Option<u64> },
    Installing { tool: Tool },
    Done { tool: Tool, version: Option<String> },
    Failed { tool: Tool, error: AppError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpUpdate {
    pub updated: bool,
    pub version: Option<String>,
}

pub type EventSink<'a> = &'a (dyn Fn(SetupEvent) + Send + Sync);

impl Services {
    fn record_path(&self) -> PathBuf {
        self.install_dir.join("installed.json")
    }

    pub async fn tool_statuses(&self) -> Vec<ToolStatus> {
        join_all(Tool::ALL.map(|t| self.tool_status(t))).await
    }

    pub async fn tool_status(&self, tool: Tool) -> ToolStatus {
        let installable = self.source(tool).is_some();
        let record: InstallRecord = settings::load(&self.record_path());
        let recorded_version = record.tools.get(tool.id()).and_then(|t| t.version.clone());
        let mut status = ToolStatus {
            tool,
            state: if installable { ToolState::Missing } else { ToolState::Unavailable },
            origin: None,
            path: None,
            version: None,
            required: tool.required(),
            installable,
            problem: None,
        };

        if let Some(loc) = tools::locate_internal(tool, &self.bin_dirs()) {
            match detect::probe(tool, &loc.path, &self.tool_env).await {
                Probe::Works(v) => {
                    return ToolStatus {
                        state: ToolState::Ready,
                        origin: Some(Origin::Internal),
                        path: Some(loc.path),
                        version: v.or(recorded_version),
                        ..status
                    };
                }
                Probe::Broken(e) => status.problem = Some(format!("{}: {e}", loc.path.display())),
            }
        }

        if let Some(path) = self.system_tool(tool) {
            match detect::probe(tool, &path, &self.tool_env).await {
                Probe::Works(Some(v)) if !detect::is_compatible(tool, &v) => {
                    status.problem = Some(format!("{}: version {v} is not supported", path.display()));
                }
                Probe::Works(v) => {
                    return ToolStatus {
                        state: ToolState::Ready,
                        origin: Some(Origin::System),
                        path: Some(path),
                        version: v,
                        problem: None,
                        ..status
                    };
                }
                Probe::Broken(e) => status.problem = Some(format!("{}: {e}", path.display())),
            }
        }
        status
    }

    /// Installs (or reinstalls) the given tools concurrently, reporting progress to `on_event`.
    /// Failures are reported per tool; the returned statuses reflect the final state.
    pub async fn install_tools(
        &self,
        tools: &[Tool],
        on_event: EventSink<'_>,
        cancel: &CancellationToken,
    ) -> Vec<ToolStatus> {
        {
            let _guard = self.install_lock.lock().await;
            join_all(tools.iter().map(|&tool| async move {
                if let Err(error) = self.install(tool, on_event, cancel).await {
                    on_event(SetupEvent::Failed { tool, error });
                }
            }))
            .await;
        }
        self.tool_statuses().await
    }

    async fn install(&self, tool: Tool, on_event: EventSink<'_>, cancel: &CancellationToken) -> AppResult<()> {
        let source = self.source(tool).ok_or_else(|| {
            AppError::new(ErrorCode::Unsupported, format!("{} is not available for this platform", tool.id()))
        })?;
        on_event(SetupEvent::Started { tool });

        let expected = match &source.checksum {
            Checksum::Sha256(h) => h.clone(),
            Checksum::SumsFile { url, name } => {
                let sums = self.downloader.text(url).await.map_err(download_error)?;
                checksum::find(&sums, name).ok_or_else(|| {
                    AppError::new(ErrorCode::DownloadFailed, format!("no checksum for {name}"))
                        .with_details(url.clone())
                })?
            }
        };

        std::fs::create_dir_all(self.install_dir.join(".staging"))?;
        let staging = tempfile::Builder::new().prefix(tool.id()).tempdir_in(self.install_dir.join(".staging"))?;
        let file_name = source.url.rsplit('/').next().unwrap_or("download");
        let downloaded = staging.path().join(file_name);
        let sha = self
            .downloader
            .to_file(&source.url, &downloaded, cancel, |downloaded, total| {
                on_event(SetupEvent::Progress { tool, downloaded, total })
            })
            .await
            .map_err(download_error)?;
        if sha != expected {
            return Err(AppError::new(ErrorCode::ChecksumMismatch, format!("{file_name}: checksum mismatch"))
                .with_details(format!("expected {expected}\nactual   {sha}\nurl      {}", source.url)));
        }

        on_event(SetupEvent::Installing { tool });
        let target = self.install_dir.join(tool.relative_path());
        match source.payload {
            Payload::Exe => {
                std::fs::create_dir_all(target.parent().unwrap_or(&self.install_dir))?;
                replace_file(&downloaded, &target)?;
            }
            Payload::Zip { dir, keep } => {
                let out = staging.path().join("out");
                archive::extract(&downloaded, dir, keep, &out)
                    .map_err(|e| AppError::new(ErrorCode::DownloadFailed, format!("cannot unpack {file_name}: {e}")))?;
                if tool.install_dir().is_empty() {
                    for entry in std::fs::read_dir(&out)? {
                        let entry = entry?;
                        replace_file(&entry.path(), &self.install_dir.join(entry.file_name()))?;
                    }
                } else {
                    let dest = self.install_dir.join(tool.install_dir());
                    if dest.exists() {
                        std::fs::remove_dir_all(&dest)?;
                    }
                    std::fs::rename(&out, &dest)?;
                }
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
        }

        let version = match detect::probe(tool, &target, &self.tool_env).await {
            Probe::Works(v) => v.or(source.version.clone()),
            Probe::Broken(e) => {
                return Err(AppError::new(
                    ErrorCode::ToolFailed,
                    format!("{} was installed but does not run", tool.id()),
                )
                .with_details(e));
            }
        };

        let record_path = self.record_path();
        let mut record: InstallRecord = settings::load(&record_path);
        record.tools.insert(
            tool.id().into(),
            InstalledTool { version: version.clone(), sha256: sha, source_url: source.url.clone() },
        );
        settings::save(&record_path, &record)?;
        on_event(SetupEvent::Done { tool, version });
        Ok(())
    }

    /// Checks whether a newer yt-dlp has been published and installs it.
    pub async fn update_ytdlp(&self, on_event: EventSink<'_>, cancel: &CancellationToken) -> AppResult<YtDlpUpdate> {
        let _guard = self.install_lock.lock().await;
        let source = self
            .source(Tool::YtDlp)
            .ok_or_else(|| AppError::new(ErrorCode::Unsupported, "yt-dlp is not available for this platform"))?;
        let Checksum::SumsFile { url, name } = &source.checksum else {
            return Err(AppError::internal("yt-dlp must be verified with a checksum file"));
        };
        let sums = self.downloader.text(url).await.map_err(download_error)?;
        let latest = checksum::find(&sums, name)
            .ok_or_else(|| AppError::new(ErrorCode::DownloadFailed, format!("no checksum for {name}")))?;

        let installed = self.install_dir.join(Tool::YtDlp.relative_path());
        let current = if installed.is_file() { Some(download::sha256_file(&installed)?) } else { None };

        let updated = if current.as_deref() == Some(latest.as_str()) {
            false
        } else {
            self.install(Tool::YtDlp, on_event, cancel).await?;
            true
        };
        self.update_settings(|s| s.last_ytdlp_check = Some(now_secs()))?;
        let version = settings::load::<InstallRecord>(&self.record_path())
            .tools
            .get(Tool::YtDlp.id())
            .and_then(|t| t.version.clone());
        Ok(YtDlpUpdate { updated, version })
    }

    /// Runs the yt-dlp update check if it was not done in the last 24 hours. Errors are
    /// returned to the caller, who will usually just log them: the next start retries.
    pub async fn auto_update_ytdlp(&self) -> AppResult<Option<YtDlpUpdate>> {
        let last = self.settings().last_ytdlp_check.unwrap_or(0);
        let installed = self.install_dir.join(Tool::YtDlp.relative_path()).is_file();
        if !installed || now_secs().saturating_sub(last) < YTDLP_CHECK_INTERVAL.as_secs() {
            return Ok(None);
        }
        self.update_ytdlp(&|_| {}, &CancellationToken::new()).await.map(Some)
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Moves `from` over `to`, replacing it (same volume).
fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_file(to)?;
    }
    std::fs::rename(from, to)
}

fn download_error(e: DownloadError) -> AppError {
    match e {
        DownloadError::Cancelled => AppError::new(ErrorCode::Cancelled, "cancelled"),
        DownloadError::Network(msg) => AppError::new(ErrorCode::Network, "download failed").with_details(msg),
        DownloadError::Http { status, url } => {
            AppError::new(ErrorCode::DownloadFailed, format!("HTTP {status}")).with_details(url)
        }
        DownloadError::Io(e) => e.into(),
    }
}
