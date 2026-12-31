use crate::errors::AppError;

#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStringExt;

/// Decode a path received from the frontend.
///
/// macOS (and Linux) accept arbitrary non-NUL bytes in file names and do not
/// guarantee UTF-8, so on Unix we keep the raw bytes instead of going through
/// `str::parse`. On Windows paths are WTF-8; Tauri serializes them as
/// UTF-16-ish JSON strings, so wide-char encoding preserves any lone
/// surrogates a raw byte copy would mangle.
fn decode_path(path: &str) -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    {
        let wide: Vec<u16> = path.encode_utf16().collect();
        std::path::PathBuf::from(std::ffi::OsString::from_wide(&wide))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path.as_bytes()))
    }
}

/// Open a file with the OS default handler.
///
/// Cross-platform: uses `start` on Windows, `open` on macOS, `xdg-open` on
/// Linux. Fails cleanly if the file doesn't exist or the launcher can't be
/// spawned.
#[tauri::command]
pub fn open_file(path: String) -> Result<(), AppError> {
    let p = decode_path(&path);
    if !p.exists() {
        return Err(AppError::file_not_found(&p));
    }

    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", &path])
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&p).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&p).spawn();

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
    let p = decode_path(&path);
    if !p.exists() {
        return Err(AppError::file_not_found(&p));
    }

    #[cfg(target_os = "windows")]
    let result = {
        // explorer requires the path with literal commas escaped; passing
        // as a single arg keeps it intact.
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path))
            .spawn()
    };

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .args(["-R"])
        .arg(&p)
        .spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = {
        // Best we can do generically: open the parent directory.
        let parent = p
            .parent()
            .ok_or_else(|| AppError::internal("path has no parent directory"))?;
        std::process::Command::new("xdg-open").arg(parent).spawn()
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
        let err =
            open_file("C:/definitely/not/a/real/path.bin".to_string()).expect_err("must fail");
        assert_eq!(err.code, "fileNotFound");
    }

    #[test]
    fn reveal_in_folder_rejects_missing_path() {
        let err = reveal_in_folder("C:/definitely/not/a/real/path.bin".to_string())
            .expect_err("must fail");
        assert_eq!(err.code, "fileNotFound");
    }

    #[test]
    fn decode_path_preserves_unicode_spaces_and_special_characters() {
        let raw = "测试 文件 & (1) #.png";
        assert_eq!(decode_path(raw), std::path::PathBuf::from(raw));
    }
}
