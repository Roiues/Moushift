use crate::errors::AppError;
use crate::settings::settings::{AppSettings, SettingsStore};
use std::sync::Arc;

/// Return the current application settings.
#[tauri::command]
pub fn get_settings(settings: tauri::State<'_, Arc<SettingsStore>>) -> AppSettings {
    settings.get()
}

/// Persist new application settings.
#[tauri::command]
pub fn save_settings(
    settings: tauri::State<'_, Arc<SettingsStore>>,
    new_settings: AppSettings,
) -> Result<(), AppError> {
    settings.save(new_settings)
}
