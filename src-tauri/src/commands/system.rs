use crate::errors::AppError;
use std::path::Path;
use std::process::Command;

/// Open a file with the OS default handler.
///
/// Cross-platform: uses `start` on Windows, `open` on macOS, `xdg-open` on
/// Linux. Fails cleanly if the file doesn't exist or the launcher can't be
/// spawned.
#[tauri::command]
pub fn open_file(path: String) -> Result<(), AppError> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(AppError::file_not_found(p));
    }

    #[cfg(target_os = "windows")]
    let result = Command::new("cmd").args(["/C", "start", "", &path]).spawn();

    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(&path).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(&path).spawn();

    result
        .map(|_| ())
        .map_err(|e| AppError::io(format!("failed to open {}: {}", path, e)))
}

/// Reveal a file in the OS file manager with the file selected.
///
/// - Windows: `explorer /select,<path>`
/// - macOS: `open -R <path>`
/// - Linux: opens the containing folder with `xdg-open` (most Linux file
///   managers don't support "select this file" via xdg-open).
#[tauri::command]
pub fn reveal_in_folder(path: String) -> Result<(), AppError> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(AppError::file_not_found(p));
    }

    #[cfg(target_os = "windows")]
    let result = {
        // explorer requires the path with literal commas escaped; passing
        // as a single arg keeps it intact.
        Command::new("explorer")
            .arg(format!("/select,{}", path))
            .spawn()
    };

    #[cfg(target_os = "macos")]
    let result = Command::new("open").args(["-R", &path]).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = {
        // Best we can do generically: open the parent directory.
        let parent = p
            .parent()
            .ok_or_else(|| AppError::internal("path has no parent directory"))?;
        Command::new("xdg-open").arg(parent).spawn()
    };

    result
        .map(|_| ())
        .map_err(|e| AppError::io(format!("failed to reveal {}: {}", path, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_file_rejects_missing_path() {
        let err = open_file("C:/definitely/not/a/real/path.bin".to_string())
            .expect_err("must fail");
        assert_eq!(err.code, "fileNotFound");
    }

    #[test]
    fn reveal_in_folder_rejects_missing_path() {
        let err = reveal_in_folder("C:/definitely/not/a/real/path.bin".to_string())
            .expect_err("must fail");
        assert_eq!(err.code, "fileNotFound");
    }
}
