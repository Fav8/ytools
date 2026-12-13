//! Tauri commands: thin adapters over [`crate::service::Services`].

use crate::error::AppResult;
use crate::service::Services;
use crate::tools::ToolLocation;
use crate::transcript::Transcript;
use crate::transcript::export::{self, ExportFormat, ExportMeta, ExportOptions};
use crate::ytdlp::info::{SubtitleTrack, VideoInfo};
use std::path::PathBuf;
use tauri::State;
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
pub fn get_tool_locations(services: State<'_, Services>) -> Vec<ToolLocation> {
    services.tool_locations()
}
