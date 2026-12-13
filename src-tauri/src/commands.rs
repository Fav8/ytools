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
