pub mod app_update;
pub mod commands;
pub mod download;
pub mod error;
pub mod job;
pub mod process;
pub mod service;
pub mod setup;
pub mod tools;
pub mod transcript;
pub mod whisper;
pub mod ytdlp;

use service::Services;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            let config_dir = app.path().app_config_dir()?;
            let mut services = Services::new(data_dir.join("bin"), Some(config_dir.join("settings.json")));
            services.default_download_dir = app.path().download_dir().ok();
            // The Visual C++ runtime needed by whisper-cli, installed next to ytools.exe.
            if let Some(dir) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("vcruntime"))) {
                services.add_library_dir(&dir);
            }

            // Keep yt-dlp fresh: YouTube changes often and old versions stop working.
            let background = services.clone();
            tauri::async_runtime::spawn(async move {
                match background.auto_update_ytdlp().await {
                    Ok(Some(u)) if u.updated => eprintln!("yt-dlp updated to {:?}", u.version),
                    Ok(_) => {}
                    Err(e) => eprintln!("yt-dlp update check failed: {e}"),
                }
            });

            app.manage(services);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_video_info,
            commands::get_youtube_transcript,
            commands::render_transcript,
            commands::export_transcript,
            commands::get_tool_statuses,
            commands::install_tools,
            commands::update_ytdlp,
            commands::get_settings,
            commands::set_allow_system_tools,
            commands::transcribe_with_whisper,
            commands::cancel_whisper,
            commands::get_models,
            commands::download_model,
            commands::delete_model,
            commands::set_whisper_model,
            commands::start_download,
            commands::cancel_download,
            commands::get_download_dir,
            commands::set_download_dir,
            app_update::check_app_update,
            app_update::install_app_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
