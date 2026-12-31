use super::super::conversion::formats::FileFormat;
use crate::errors::AppError;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Owns where converted files go and how they are named.
///
/// Default policy (V0.1): save next to the source file, reuse the source
/// name with the new extension, and never silently overwrite an existing
/// file — fall back to `name (1).ext`, `name (2).ext`, ...
pub struct OutputManager;

impl Default for OutputManager {
    fn default() -> Self {
        Self
    }
}

impl OutputManager {
    pub fn new() -> Self {
        Self
    }

    /// Compute a unique output path using the legacy "next to input"
    /// directory policy.
    pub fn resolve_output_path(
        &self,
        input: &Path,
        output_format: &FileFormat,
    ) -> Result<PathBuf, AppError> {
        self.resolve_output_path_in(input, output_format, input.parent())
    }

    /// Compute a unique output path, optionally in a caller-supplied
    /// directory. `None` preserves the legacy input-parent behaviour.
    ///
    /// If the requested directory does not exist, we attempt to create it.
    /// A failure here surfaces as `outputDirNotWritable` so the UI can
    /// tell the user to pick a different folder.
    pub fn resolve_output_path_in(
        &self,
        input: &Path,
        output_format: &FileFormat,
        output_directory: Option<&Path>,
    ) -> Result<PathBuf, AppError> {
        let dir =
            output_directory.unwrap_or_else(|| input.parent().unwrap_or_else(|| Path::new(".")));
        if !dir.exists() {
            fs::create_dir_all(dir).map_err(|_| AppError::output_dir_not_writable(dir))?;
        }
        if !dir.is_dir() {
            return Err(AppError::output_dir_not_writable(dir));
        }

        let stem = input
            .file_stem()
            .ok_or_else(|| AppError::conversion_failed("File has no base name"))?
            .to_string_lossy()
            .to_string();

        Ok(self.first_available(dir, &format!("{}.{}", stem, output_format.ext())))
    }

    /// Compute a unique path inside `dir` for a caller-supplied filename
    /// (used by PDF tools that produce several files, e.g. page renders).
    pub fn resolve_unique(&self, dir: &Path, filename: &str) -> Result<PathBuf, AppError> {
        if !dir.exists() {
            fs::create_dir_all(dir).map_err(|_| AppError::output_dir_not_writable(dir))?;
        }
        if !dir.is_dir() {
            return Err(AppError::output_dir_not_writable(dir));
        }
        Ok(self.first_available(dir, filename))
    }

    /// First candidate filename that does not exist yet.
    fn first_available(&self, dir: &Path, filename: &str) -> PathBuf {
        let candidate = dir.join(filename);
        if !candidate.exists() {
            return candidate;
        }

        let (stem, ext) = match filename.rfind('.') {
            Some(idx) => (&filename[..idx], &filename[idx..]),
            None => (filename, ""),
        };

        let mut n: u32 = 1;
        loop {
            let next = dir.join(format!("{} ({}){}", stem, n, ext));
            if !next.exists() {
                return next;
            }
            n += 1;
        }
    }

    /// Persist bytes to `path`, surfacing friendly errors on failure.
    pub fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), AppError> {
        let mut file =
            fs::File::create(path).map_err(|e| AppError::output_create_failed(path, e))?;
        file.write_all(bytes)
            .map_err(|e| AppError::output_create_failed(path, e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn does_not_overwrite_existing_target() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("photo.webp");
        std::fs::write(&input, b"webp").unwrap();

        let existing = dir.path().join("photo.png");
        std::fs::write(&existing, b"keep me").unwrap();

        let manager = OutputManager::new();
        let first = manager
            .resolve_output_path(&input, &FileFormat::Png)
            .unwrap();
        assert_eq!(
            first.file_name().unwrap().to_string_lossy(),
            "photo (1).png"
        );
        assert!(!first.exists());

        // The original must never be touched.
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "keep me");
    }

    #[test]
    fn increments_until_a_free_name_is_found() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("photo.webp");
        std::fs::write(&input, b"webp").unwrap();

        std::fs::write(dir.path().join("photo.png"), b"1").unwrap();
        std::fs::write(dir.path().join("photo (1).png"), b"2").unwrap();
        std::fs::write(dir.path().join("photo (2).png"), b"3").unwrap();

        let manager = OutputManager::new();
        let next = manager
            .resolve_output_path(&input, &FileFormat::Png)
            .unwrap();
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "photo (3).png");
    }

    #[test]
    fn uses_plain_name_when_target_is_free() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("photo.webp");
        std::fs::write(&input, b"webp").unwrap();

        let manager = OutputManager::new();
        let next = manager
            .resolve_output_path(&input, &FileFormat::Jpg)
            .unwrap();
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "photo.jpg");
    }

    #[test]
    fn write_creates_file_with_contents() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("out.txt");
        OutputManager::new().write(&target, b"hello").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"hello");
    }

    #[test]
    fn creates_missing_output_directory() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("photo.webp");
        std::fs::write(&input, b"webp").unwrap();
        let missing = dir.path().join("nested").join("output");

        let manager = OutputManager::new();
        let next = manager
            .resolve_output_path_in(&input, &FileFormat::Png, Some(&missing))
            .unwrap();
        assert!(missing.is_dir());
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "photo.png");
    }

    #[test]
    fn resolve_unique_creates_missing_directory() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("a").join("b");
        let manager = OutputManager::new();
        let path = manager.resolve_unique(&missing, "file.txt").unwrap();
        assert!(missing.is_dir());
        assert_eq!(path.file_name().unwrap().to_string_lossy(), "file.txt");
    }
}
