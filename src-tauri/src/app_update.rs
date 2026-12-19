//! Updating ytools itself. Updates are published on GitHub Releases and signed: the plugin
//! refuses anything that does not match the public key in `tauri.conf.json`.

use crate::commands::ModelProgress;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::service::Services;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdate {
    pub version: String,
}

async fn find(app: &AppHandle) -> AppResult<Option<Update>> {
    match app.updater().map_err(update_error)?.check().await {
        // Nothing published yet.
        Err(Error::ReleaseNotFound) => Ok(None),
        other => other.map_err(update_error),
    }
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> AppResult<Option<AppUpdate>> {
    Ok(find(&app).await?.map(|u| AppUpdate { version: u.version }))
}

/// Downloads, verifies and installs the update. On success ytools restarts, so this only
/// returns on failure. Refused while a transcription or a download would be lost.
#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    services: State<'_, Services>,
    on_progress: Channel<ModelProgress>,
) -> AppResult<()> {
    let busy = || AppError::new(ErrorCode::Busy, "a transcription or a download is running");
    if services.is_busy() {
        return Err(busy());
    }
    let update = find(&app)
        .await?
        .ok_or_else(|| AppError::new(ErrorCode::DownloadFailed, "the update is no longer available"))?;
    let mut downloaded = 0;
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = on_progress.send(ModelProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(update_error)?;
    // Something may have started during the download.
    if services.is_busy() {
        return Err(busy());
    }
    // On Windows this starts the installer, which closes and reopens ytools.
    update.install(bytes).map_err(update_error)?;
    app.restart()
}

fn update_error(e: Error) -> AppError {
    let code = match &e {
        Error::Reqwest(_) | Error::Network(_) => ErrorCode::Network,
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => ErrorCode::ChecksumMismatch,
        Error::Io(_) => ErrorCode::Io,
        _ => ErrorCode::DownloadFailed,
    };
    AppError::new(code, "could not update ytools").with_details(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_classified() {
        assert_eq!(update_error(Error::Network("offline".into())).code, ErrorCode::Network);
        assert_eq!(update_error(Error::SignatureUtf8("x".into())).code, ErrorCode::ChecksumMismatch);
        assert_eq!(update_error(Error::TargetNotFound("x".into())).code, ErrorCode::DownloadFailed);
    }
}
