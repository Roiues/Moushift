use crate::errors::AppError;
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Pdfium is C++ code that is not safe to call concurrently, so every Pdfium
/// access goes through this lock. Rendering a full document keeps the lock for
/// the whole operation.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

/// The resolved path of the bundled pdfium library, provided by the Tauri app
/// at startup. On macOS the library is bundled at
/// `Contents/Resources/MacOS/libpdfium.dylib`, which is *not* on the
/// executable-relative fallback search path, so this explicit path is what
/// makes PDFium resolvable inside an installed .app. Falls back to a search
/// when unset (e.g. in unit tests).
static RESOURCE_DLL_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

/// One Pdfium instance, bound exactly once per process.
static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

/// Store the canonical path of the bundled pdfium library so every command
/// and converter resolves the same runtime. Called once during app setup.
pub fn set_resource_dll_path(path: Option<PathBuf>) {
    let _ = RESOURCE_DLL_PATH.set(path);
}

/// Serializes access to the Pdfium runtime.
pub fn lock() -> MutexGuard<'static, ()> {
    PDFIUM_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The process-wide Pdfium runtime, initialized lazily on first use.
pub fn pdfium() -> Result<&'static Pdfium, AppError> {
    let pdfium = PDFIUM.get_or_init(|| {
        let explicit = RESOURCE_DLL_PATH.get().and_then(|p| p.clone());
        let path = locate_library(explicit.as_deref()).ok_or_else(|| {
            let name = Pdfium::pdfium_platform_library_name();
            format!(
                "{} could not be located; the PDF runtime is missing",
                Path::new(&name).display()
            )
        })?;
        Pdfium::bind_to_library(&path)
            .map_err(|e| format!("could not load pdfium runtime at {}: {}", path.display(), e))
            .map(Pdfium::new)
    });
    pdfium
        .as_ref()
        .map_err(|e| AppError::pdf_runtime_missing(e.clone()))
}

/// Find the pdfium library, trying (in order): the path supplied by the app
/// (resource dir), the directory of the current executable, the directory
/// above it (test executables live in `target/<profile>/deps`), the current
/// working directory, and common `target/<profile>` locations relative to the
/// working directory.
fn locate_library(explicit: Option<&Path>) -> Option<PathBuf> {
    let name = Pdfium::pdfium_platform_library_name();

    if let Some(path) = explicit {
        if path.is_file() {
            return Some(path.to_path_buf());
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&name));
            if let Some(profile) = dir.parent() {
                candidates.push(profile.join(&name));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(&name));
        candidates.push(cwd.join("target").join("debug").join(&name));
        candidates.push(cwd.join("target").join("release").join(&name));
    }
    if let Ok(env_path) = std::env::var("PDFIUM_DLL_PATH") {
        candidates.push(PathBuf::from(env_path));
    }

    candidates.into_iter().find(|c| c.is_file())
}
