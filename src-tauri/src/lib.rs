pub mod commands;
pub mod error;
pub mod process;
pub mod service;
pub mod tools;
pub mod transcript;
pub mod ytdlp;

use service::Services;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_bin_dir = app.path().app_local_data_dir().ok().map(|d| d.join("bin"));
            app.manage(Services { bin_dirs: tools::search_dirs(app_bin_dir), tool_env: Vec::new() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_video_info,
            commands::get_youtube_transcript,
            commands::render_transcript,
            commands::export_transcript,
            commands::get_tool_locations,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
