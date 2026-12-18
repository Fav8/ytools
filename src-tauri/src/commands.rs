//! Tauri commands: thin adapters over [`crate::service::Services`].

use crate::error::AppResult;
use crate::service::Services;
use crate::setup::settings::AppSettings;
use crate::setup::{SetupEvent, ToolStatus, YtDlpUpdate};
use crate::tools::Tool;
use crate::transcript::Transcript;
use crate::transcript::export::{self, ExportFormat, ExportMeta, ExportOptions};
use crate::ytdlp::info::{SubtitleTrack, VideoInfo};
use std::path::PathBuf;
use tauri::State;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

#[tauri::command]
pub async fn get_video_info(services: State<'_, Services>, url: String) -> AppResult<VideoInfo> {
    services.video_info(&url, &CancellationToken::new()).await
}

#[tauri::command]
pub async fn get_youtube_transcript(
    services: State<'_, Services>,
    url: String,
    track: SubtitleTrack,
) -> AppResult<Transcript> {
    services.youtube_transcript(&url, &track, &CancellationToken::new()).await
}

#[tauri::command]
pub fn render_transcript(
    transcript: Transcript,
    format: ExportFormat,
    meta: ExportMeta,
    options: ExportOptions,
) -> String {
    export::render(format, &transcript, &meta, options)
}

#[tauri::command]
pub async fn export_transcript(
    path: PathBuf,
    transcript: Transcript,
    format: ExportFormat,
    meta: ExportMeta,
    options: ExportOptions,
) -> AppResult<()> {
    let text = export::render(format, &transcript, &meta, options);
    tokio::fs::write(&path, text).await?;
    Ok(())
}

#[tauri::command]
pub async fn get_tool_statuses(services: State<'_, Services>) -> AppResult<Vec<ToolStatus>> {
    Ok(services.tool_statuses().await)
}

#[tauri::command]
pub async fn install_tools(
    services: State<'_, Services>,
    tools: Vec<Tool>,
    on_event: Channel<SetupEvent>,
) -> AppResult<Vec<ToolStatus>> {
    let sink = move |e: SetupEvent| {
        let _ = on_event.send(e);
    };
    Ok(services.install_tools(&tools, &sink, &CancellationToken::new()).await)
}

#[tauri::command]
pub async fn update_ytdlp(services: State<'_, Services>, on_event: Channel<SetupEvent>) -> AppResult<YtDlpUpdate> {
    let sink = move |e: SetupEvent| {
        let _ = on_event.send(e);
    };
    services.update_ytdlp(&sink, &CancellationToken::new()).await
}

#[tauri::command]
pub fn get_settings(services: State<'_, Services>) -> AppSettings {
    services.settings()
}

#[tauri::command]
pub fn set_allow_system_tools(services: State<'_, Services>, allow: bool) -> AppResult<AppSettings> {
    services.update_settings(|s| s.allow_system_tools = allow)
}

// ---- Whisper ----------------------------------------------------------------------------

use crate::whisper::models::{ModelId, ModelStatus};
use crate::whisper::pipeline::{WhisperEvent, WhisperRequest};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[tauri::command]
pub async fn transcribe_with_whisper(
    services: State<'_, Services>,
    request: WhisperRequest,
    on_event: Channel<WhisperEvent>,
) -> AppResult<Transcript> {
    let sink = move |e: WhisperEvent| {
        let _ = on_event.send(e);
    };
    services.transcribe_with_whisper(&request, &sink).await
}

#[tauri::command]
pub fn cancel_whisper(services: State<'_, Services>) -> bool {
    services.cancel_whisper()
}

#[tauri::command]
pub fn get_models(services: State<'_, Services>) -> Vec<ModelStatus> {
    services.model_statuses()
}

#[tauri::command]
pub async fn download_model(
    services: State<'_, Services>,
    model: ModelId,
    on_progress: Channel<ModelProgress>,
) -> AppResult<Vec<ModelStatus>> {
    let sink = move |downloaded: u64, total: Option<u64>| {
        let _ = on_progress.send(ModelProgress { downloaded, total });
    };
    services.download_model(model, &sink, &CancellationToken::new()).await?;
    Ok(services.model_statuses())
}

#[tauri::command]
pub fn delete_model(services: State<'_, Services>, model: ModelId) -> AppResult<Vec<ModelStatus>> {
    services.delete_model(model)?;
    Ok(services.model_statuses())
}

#[tauri::command]
pub fn set_whisper_model(services: State<'_, Services>, model: ModelId) -> AppResult<AppSettings> {
    services.update_settings(|s| s.whisper_model = model)
}

// ---- Download ---------------------------------------------------------------------------

use crate::download::{DownloadEvent, DownloadRequest, DownloadedFile};

#[tauri::command]
pub async fn start_download(
    services: State<'_, Services>,
    request: DownloadRequest,
    on_event: Channel<DownloadEvent>,
) -> AppResult<DownloadedFile> {
    let sink = move |e: DownloadEvent| {
        let _ = on_event.send(e);
    };
    services.download(&request, &sink).await
}

#[tauri::command]
pub fn cancel_download(services: State<'_, Services>) -> bool {
    services.cancel_download()
}

#[tauri::command]
pub fn get_download_dir(services: State<'_, Services>) -> Option<PathBuf> {
    services.download_dir()
}

#[tauri::command]
pub fn set_download_dir(services: State<'_, Services>, path: PathBuf) -> AppResult<AppSettings> {
    services.update_settings(|s| s.download_dir = Some(path))
}
