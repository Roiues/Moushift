pub mod commands;
pub mod conversion;
pub mod errors;
pub mod files;
mod logging;

use std::sync::Arc;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    log::info!("Moushift v{} starting", env!("CARGO_PKG_VERSION"));

    let manager = Arc::new(conversion::manager::ConverterManager::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(manager)
        .invoke_handler(tauri::generate_handler![
            commands::file_commands::inspect_file,
            commands::file_commands::available_formats,
            commands::conversion_commands::convert_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
