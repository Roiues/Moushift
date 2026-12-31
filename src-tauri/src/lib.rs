pub mod commands;
pub mod conversion;
pub mod errors;
pub mod files;
mod logging;
pub mod pdf;
pub mod settings;

use std::sync::Arc;
use tauri::Manager;

/// Filesystem location for the conversion task history database.
///
/// Uses the platform's app data directory (`%APPDATA%` on Windows,
/// `~/Library/Application Support` on macOS, `~/.local/share` on Linux)
/// so the DB is independent of wherever the user happened to launch the
/// app from. Falls back to the current directory if the app data dir is
/// somehow unresolvable.
fn history_db_path() -> std::path::PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let dir = base.join("moushift");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!(
            "could not create app data directory {}: {}",
            dir.display(),
            e
        );
    }
    dir.join("history.sqlite")
}

/// Filesystem location for the application settings JSON file.
fn settings_path() -> std::path::PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let dir = base.join("moushift");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!(
            "could not create app data directory {}: {}",
            dir.display(),
            e
        );
    }
    dir.join("settings.json")
}

/// Resolve the bundled PDFium runtime for the current platform.
///
/// On macOS Tauri resource targets are relative to `Contents/Resources`, so
/// the dylib is bundled at `Contents/Resources/MacOS/libpdfium.dylib`. In dev
/// builds the resource-dir layout does not exist; `build.rs` drops the dylib
/// next to the debug executable and the runtime search picks it up there.
#[cfg(target_os = "macos")]
fn pdfium_resource_path(app: &tauri::App) -> Option<std::path::PathBuf> {
    app.path()
        .resolve(
            "MacOS/libpdfium.dylib",
            tauri::path::BaseDirectory::Resource,
        )
        .ok()
        .filter(|p| p.is_file())
}

/// On Windows the DLL is bundled under `resources/pdfium.dll` relative to the
/// resource directory.
#[cfg(target_os = "windows")]
fn pdfium_resource_path(app: &tauri::App) -> Option<std::path::PathBuf> {
    app.path()
        .resolve("resources/pdfium.dll", tauri::path::BaseDirectory::Resource)
        .ok()
}

/// Other platforms are not currently bundled with a PDFium runtime.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn pdfium_resource_path(_app: &tauri::App) -> Option<std::path::PathBuf> {
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    log::info!("Moushift v{} starting", env!("CARGO_PKG_VERSION"));

    let manager = Arc::new(conversion::manager::ConverterManager::new());

    // Conversion queue infrastructure. The scheduler wraps the executor
    // (ConverterManager via the adapter) and the task store. Concurrency
    // is capped at 2 to stay friendly on low-RAM machines while still
    // overlapping I/O and CPU work.
    let task_manager = Arc::new(conversion::task_manager::TaskManager::new());

    // Resolve the history DB inside the platform's app data directory so
    // it survives regardless of the process working directory.
    let history_store = Arc::new(
        conversion::history::TaskHistoryStore::open(history_db_path())
            .expect("failed to open task history database"),
    );

    // Load application settings from the app data directory. The store
    // creates a default config on first run.
    let settings_store = Arc::new(
        settings::settings::SettingsStore::open(settings_path())
            .expect("failed to open settings store"),
    );
    let max_concurrent = settings_store.get().max_concurrent_tasks;
    log::info!("max concurrent conversion tasks: {}", max_concurrent);

    let executor: Arc<conversion::executor::ConverterManagerExecutor> = Arc::new(
        conversion::executor::ConverterManagerExecutor::new(Arc::clone(&manager)),
    );
    let scheduler = Arc::new(conversion::queue_scheduler::QueueScheduler::new(
        executor,
        Arc::clone(&task_manager),
        max_concurrent,
    ));

    let scheduler_for_setup = Arc::clone(&scheduler);
    let task_manager_for_setup = Arc::clone(&task_manager);
    let history_for_setup = Arc::clone(&history_store);
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(manager)
        .manage(Arc::clone(&scheduler))
        .manage(Arc::clone(&task_manager))
        .manage(Arc::clone(&history_store))
        .manage(Arc::clone(&settings_store))
        .setup(move |app| {
            // Point the PDF runtime at the bundled pdfium library so both dev
            // and installed builds resolve the same library without network
            // access.
            let resource = pdfium_resource_path(app);
            log::info!("pdfium runtime resource path: {:?}", resource);
            pdf::runtime::set_resource_dll_path(resource);

            // Forward scheduler progress events to the frontend as Tauri
            // events. Slow subscribers see `Lagged` and can re-pull task
            // snapshots via the `get_all_conversion_tasks` command.
            let mut rx = scheduler_for_setup.subscribe_progress();
            let app_handle = app.handle().clone();
            let history_forwarder = Arc::clone(&history_for_setup);
            let task_manager_forwarder = Arc::clone(&task_manager_for_setup);
            let settings_for_setup = Arc::clone(&settings_store);
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(500));
                // Observer-side dedup: remember which terminal snapshot we
                // already wrote so we don't re-upsert the same finished_at
                // on every tick.
                let mut persisted: std::collections::HashMap<String, Option<u64>> =
                    std::collections::HashMap::new();
                loop {
                    interval.tick().await;
                    for task in task_manager_forwarder.get_all_tasks() {
                        if !matches!(
                            task.status,
                            conversion::task::TaskStatus::Success
                                | conversion::task::TaskStatus::Failed
                                | conversion::task::TaskStatus::Cancelled
                        ) {
                            continue;
                        }
                        if let Some(&prev_finished_at) = persisted.get(&task.id) {
                            if prev_finished_at == task.finished_at {
                                continue;
                            }
                        }
                        if let Err(e) = history_forwarder.persist_terminal(&task) {
                            log::warn!("failed to persist task {} history: {}", task.id, e);
                        } else {
                            persisted.insert(task.id.clone(), task.finished_at);
                            // Enforce retention after each new terminal write.
                            let max = settings_for_setup.get().max_history_entries;
                            if let Err(e) = history_forwarder.prune(max) {
                                log::warn!("failed to prune task history: {}", e);
                            }
                        }
                    }
                }
            });
            tauri::async_runtime::spawn(async move {
                use tauri::Emitter;
                loop {
                    match rx.recv().await {
                        Ok(notification) => {
                            if let Err(e) = app_handle.emit("conversion-progress", &notification) {
                                log::warn!(
                                    "failed to emit progress for task {}: {}",
                                    notification.task_id,
                                    e
                                );
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                            log::warn!("UI lagged {} progress events", n);
                            // The frontend can call get_all_conversion_tasks
                            // to re-sync; we don't push a special event here.
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                            log::info!("progress broadcast closed; stopping forwarder");
                            break;
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::file_commands::inspect_file,
            commands::file_commands::available_formats,
            commands::conversion_commands::convert_file,
            commands::conversion::submit_conversion,
            commands::conversion::cancel_conversion,
            commands::conversion::get_conversion_task,
            commands::conversion::get_all_conversion_tasks,
            commands::conversion::get_conversion_history,
            commands::conversion::clear_conversion_history,
            commands::pdf_commands::create_pdf_from_images,
            commands::pdf_commands::merge_pdfs,
            commands::pdf_commands::split_pdf,
            commands::pdf_commands::extract_pages,
            commands::pdf_commands::rotate_pdf,
            commands::system::open_file,
            commands::system::reveal_in_folder,
            commands::dialog::choose_output_directory,
            commands::settings::get_settings,
            commands::settings::save_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
