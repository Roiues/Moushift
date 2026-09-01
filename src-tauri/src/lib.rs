pub mod commands;
pub mod conversion;
pub mod errors;
pub mod files;
pub mod pdf;
mod logging;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    log::info!("Moushift v{} starting", env!("CARGO_PKG_VERSION"));

    let manager = Arc::new(conversion::manager::ConverterManager::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(manager)
        .setup(|app| {
            // Point the PDF runtime at the bundled pdfium.dll so both dev and
            // installed builds resolve the same library without network access.
            let dll = app
                .path()
                .resolve(
                    "resources/pdfium.dll",
                    tauri::path::BaseDirectory::Resource,
                )
                .ok();
            log::info!("pdfium runtime resource path: {:?}", dll);
            pdf::runtime::set_resource_dll_path(dll);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::file_commands::inspect_file,
            commands::file_commands::available_formats,
            commands::conversion_commands::convert_file,
            commands::pdf_commands::create_pdf_from_images,
            commands::pdf_commands::merge_pdfs,
            commands::pdf_commands::split_pdf,
            commands::pdf_commands::extract_pages,
            commands::pdf_commands::rotate_pdf,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
