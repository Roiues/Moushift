# Changelog

Notable changes to Moushift. Detailed per-release notes live in
[`docs/releases/`](docs/releases/).

## [0.3.0] — Unreleased (release preparation)

Full notes: [docs/releases/v0.3.0.md](docs/releases/v0.3.0.md).

### Added

- Batch task workflow: `QueueScheduler` with bounded concurrency, `TaskManager`,
  cooperative task cancellation, live progress events, and a task list UI.
- Persistent SQLite conversion history (`history.sqlite`) and persistent
  settings (`settings.json`).
- Output management with custom output directory and non-overwriting names.
- macOS Apple Silicon (arm64) build target: bundled arm64 `libpdfium.dylib`,
  `open` / `open -R`, `.app` and DMG packaging, `hardenedRuntime` configured.
- GitHub Actions cross-platform CI (`.github/workflows/build.yml`) building,
  testing, and packaging Windows x64 and macOS arm64 and uploading installers
  as workflow artifacts.

### Changed

- Unified the Moushift application version to `0.3.0`.
- Split Tauri bundle resources into platform-specific config files so each
  bundle ships only its own PDFium runtime.
- macOS arm64 bundles require macOS 13 or later, matching the bundled PDFium
  runtime; Intel macOS remains unsupported.
- Updated Vite and affected transitive build dependencies to patch-level
  security releases (no unrelated dependency upgrades).
- README updated for cross-platform support status, CI, and signing status.

### Fixed

- Removed the three pre-existing Rust compiler warnings; sources formatted
  with rustfmt.
- Platform-native path decoding for open-file / reveal-in-folder commands
  (Unicode, spaces, special characters).
- macOS PDFium runtime resolution from `Contents/Resources/MacOS/libpdfium.dylib`.
- Stabilized queue scheduler completion and cancellation cleanup so terminal
  task state and control-table cleanup remain consistent under concurrent
  completion and cancellation.

## [0.2.0]

See [RELEASE_NOTES_v0.2.0.md](RELEASE_NOTES_v0.2.0.md).

## [0.1.0]

Initial image conversion release (PNG, JPG, JPEG, WEBP, BMP).