use crate::errors::AppError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Application settings persisted to a JSON file in the app data directory.
///
/// This is a simple, flat structure for v3. Fields are intentionally
/// optional where the UI can fall back to a sensible default, so an old
/// config file never breaks startup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// UI language, e.g. "en" or "zh-CN".
    #[serde(default = "default_language")]
    pub language: String,

    /// UI theme: "light" | "dark" | "system".
    #[serde(default = "default_theme")]
    pub theme: String,

    /// Default output directory for conversions. `None` means "same as input".
    #[serde(default)]
    pub default_output_directory: Option<String>,

    /// Preferred default output format (e.g. "png", "jpg"). The conversion
    /// panel may still override per-file.
    #[serde(default)]
    pub default_format: Option<String>,

    /// Default JPEG/WebP quality (1..=100). `None` uses the converter default.
    #[serde(default)]
    pub default_quality: Option<u8>,

    /// Maximum number of concurrent conversion tasks.
    #[serde(default = "default_max_concurrent_tasks")]
    pub max_concurrent_tasks: usize,

    /// How many history entries the UI should request by default.
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,

    /// Maximum number of terminal tasks to keep in the SQLite history.
    /// Older rows are deleted after each upsert when this cap is exceeded.
    #[serde(default = "default_max_history_entries")]
    pub max_history_entries: usize,
}

fn default_language() -> String {
    "en".to_string()
}

fn default_theme() -> String {
    "system".to_string()
}

fn default_max_concurrent_tasks() -> usize {
    2
}

fn default_history_limit() -> usize {
    100
}

fn default_max_history_entries() -> usize {
    1000
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: default_language(),
            theme: default_theme(),
            default_output_directory: None,
            default_format: None,
            default_quality: None,
            max_concurrent_tasks: default_max_concurrent_tasks(),
            history_limit: default_history_limit(),
            max_history_entries: default_max_history_entries(),
        }
    }
}

/// Loads and saves [`AppSettings`] to a JSON file.
///
/// The store keeps an in-memory copy behind a mutex so reads are cheap and
/// writes are atomic (write to temp file, then rename).
pub struct SettingsStore {
    path: PathBuf,
    settings: Mutex<AppSettings>,
}

impl SettingsStore {
    /// Open the settings file at `path`, creating it with defaults if it
    /// doesn't exist.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref().to_path_buf();
        let settings = if path.exists() {
            let raw = std::fs::read_to_string(&path)
                .map_err(|e| AppError::io(format!("failed to read settings: {e}")))?;
            serde_json::from_str(&raw)
                .map_err(|e| AppError::internal(format!("failed to parse settings: {e}")))?
        } else {
            let defaults = AppSettings::default();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| AppError::io(format!("failed to create settings dir: {e}")))?;
            }
            let json = serde_json::to_string_pretty(&defaults)
                .map_err(|e| AppError::internal(e.to_string()))?;
            std::fs::write(&path, json)
                .map_err(|e| AppError::io(format!("failed to write default settings: {e}")))?;
            defaults
        };
        Ok(Self {
            path,
            settings: Mutex::new(settings),
        })
    }

    /// Return a copy of the current settings.
    pub fn get(&self) -> AppSettings {
        self.settings
            .lock()
            .expect("settings mutex poisoned")
            .clone()
    }

    /// Replace the current settings and persist them to disk.
    pub fn save(&self, new_settings: AppSettings) -> Result<(), AppError> {
        let json = serde_json::to_string_pretty(&new_settings)
            .map_err(|e| AppError::internal(e.to_string()))?;

        // Write to a temp file first, then rename for atomicity.
        let tmp_path = self.path.with_extension("json.tmp");
        std::fs::write(&tmp_path, json)
            .map_err(|e| AppError::io(format!("failed to write settings: {e}")))?;
        std::fs::rename(&tmp_path, &self.path)
            .map_err(|e| AppError::io(format!("failed to persist settings: {e}")))?;

        *self.settings.lock().expect("settings mutex poisoned") = new_settings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_sane() {
        let s = AppSettings::default();
        assert_eq!(s.language, "en");
        assert_eq!(s.theme, "system");
        assert_eq!(s.max_concurrent_tasks, 2);
        assert_eq!(s.history_limit, 100);
        assert_eq!(s.max_history_entries, 1000);
    }

    #[test]
    fn settings_round_trip_through_store() {
        let dir = std::env::temp_dir().join("moushift-test-settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");

        let store = SettingsStore::open(&path).unwrap();
        let mut s = store.get();
        s.language = "zh-CN".to_string();
        s.max_concurrent_tasks = 4;
        store.save(s.clone()).unwrap();

        // Re-open and verify persistence.
        let store2 = SettingsStore::open(&path).unwrap();
        let loaded = store2.get();
        assert_eq!(loaded.language, "zh-CN");
        assert_eq!(loaded.max_concurrent_tasks, 4);
    }

    #[test]
    fn missing_file_creates_defaults() {
        let dir = std::env::temp_dir().join("moushift-test-settings-missing");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");

        let store = SettingsStore::open(&path).unwrap();
        assert!(path.exists());
        assert_eq!(store.get().language, "en");
    }

    #[test]
    fn max_concurrent_tasks_is_read_from_config() {
        let dir = std::env::temp_dir().join("moushift-test-settings-concurrency");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");

        // Write a custom config before opening the store.
        let mut custom = AppSettings::default();
        custom.max_concurrent_tasks = 7;
        let json = serde_json::to_string_pretty(&custom).unwrap();
        std::fs::write(&path, json).unwrap();

        let store = SettingsStore::open(&path).unwrap();
        assert_eq!(store.get().max_concurrent_tasks, 7);
    }
}
