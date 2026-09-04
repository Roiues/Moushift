# Phase 6C-Mac Report

## Environment

- Mac architecture: **arm64 (Apple Silicon)**
- macOS: **14.5 (23F79)**
- Node: **v26.8.1** / npm **11.19.0** (Homebrew)
- Rust: **rustc 1.98.1 / cargo 1.98.1** (rustup, stable-aarch64-apple-darwin)

## Build

| Step | Result |
|---|---|
| `npm ci` + `npm run build` | ✅ clean (64 modules, ~555ms) |
| `cargo check` | ✅ 0 errors |
| `cargo check --all-targets` | 3 pre-existing warnings only (unused var / needless `mut` in tests — unchanged from baseline, not macOS-specific) |
| `cargo test` | ✅ **133 lib tests + 6 e2e, 0 failed, 0 skipped** — including all PDFium-dependent tests (PDF→PNG/JPG render, progress, cancellation, multi-page) |
| `npm run tauri build` | ✅ `Moushift.app` + `Moushift_0.2.0_aarch64.dmg` (20 MB) |

## macOS Issues Found

1. **No macOS PDFium runtime existed (release-blocking).** Repo shipped only
   `resources/pdfium.dll` (Windows). `build.rs`, `tauri.conf.json`
   `bundle.resources`, and the runtime setup path in `lib.rs` all referenced
   the `.dll` unconditionally, so a macOS build could never load PDFium.
2. **Tauri resource targets are relative to `Contents/Resources`.** My first
   attempt mapped the dylib to `MacOS/libpdfium.dylib` expecting
   `Contents/MacOS`; it actually landed at `Contents/Resources/MacOS/`.
   The runtime lookup now resolves exactly that path (see PDFium section).
3. **Path decoding was not byte-preserving on Unix.** `open_file` /
   `reveal_in_folder` used `Path::new(&String)`, which is fine for valid
   UTF-8 but does not preserve non-UTF-8 macOS filenames. Paths are now
   decoded into a platform-native `OsString` (raw bytes on Unix via
   `OsStrExt::from_bytes`, wide chars on Windows) before spawning
   `open` / `open -R`. Arguments were already passed via
   `std::process::Command` (no shell string interpolation), so spaces and
   Unicode were already safe — this closes the remaining byte-level gap.
4. **First `cargo check` failure was my own edit** (`OsString` isn't
   `Display` in pdfium-render 0.9.3's `pdfium_platform_library_name()`);
   fixed by formatting with `{:?}`.

## Files Modified

- `src-tauri/tauri.conf.json` — object-form `bundle.resources` mapping
  `resources/macos/libpdfium.dylib` → `MacOS/libpdfium.dylib`; added
  `bundle.macOS.hardenedRuntime`.
- `src-tauri/build.rs` — platform-aware copy of the pdfium library next to
  dev/test/release binaries (`libpdfium.dylib` on macOS, `pdfium.dll` on
  Windows); emits a cargo warning if the library is missing instead of
  silently skipping.
- `src-tauri/src/lib.rs` — macOS pdfium path resolution via
  `BaseDirectory::Resource` + `MacOS/libpdfium.dylib`, with a file-exists
  filter so dev builds fall back to the executable-relative search.
- `src-tauri/src/pdf/runtime.rs` — platform library name in the error
  message (was hardcoded `pdfium.dll`); doc comments updated.
- `src-tauri/src/commands/system.rs` — platform-native path decoding for
  `open_file` / `reveal_in_folder`.
- `src-tauri/src/errors/mod.rs`, `src-tauri/Cargo.toml` — comment updates.
- `src-tauri/resources/macos/libpdfium.dylib` — **new** (arm64, 7.2 MB).

All committed on branch **`phase-6c-mac`** (commit `eb3891b`), based on
`main` @ `d78ce7a`. Push skipped: no GitHub credentials on this machine.

## PDFium

- **dylib path (source):** `src-tauri/resources/macos/libpdfium.dylib`
- **dylib path (bundle):** `Moushift.app/Contents/Resources/MacOS/libpdfium.dylib`
- **Architecture:** `Mach-O 64-bit dynamically linked shared library arm64`
  (thin, not fat — correct for Apple Silicon; an Intel build would need the
  `pdfium-mac-x64` artifact instead).
- **Source:** bblanchon/pdfium-binaries `chromium/8035` release
  (`pdfium-mac-arm64.tgz`), the standard prebuilt used by pdfium-render;
  license (`pdfium-LICENSE.txt`) ships in the bundle.
- **Bundling method:** `tauri.conf.json` `bundle.resources` object map;
  Tauri signs the dylib with the same adhoc signature as the app.
- **Runtime loading method:** `pdfium-render` 0.9.3 `libloading` dynamic
  binding. At startup `lib.rs` resolves
  `Contents/Resources/MacOS/libpdfium.dylib` and hands it to
  `pdf::runtime::set_resource_dll_path`; `runtime.rs` binds once per process
  behind a global mutex (pdfium is not thread-safe). In dev/test the
  fallback search finds the copy that `build.rs` places next to the
  executable. Install name is `./libpdfium.dylib` and links only against
  system frameworks — verified loadable on arm64 (all PDF tests passed).

## Functional Validation

| Check | Result | Evidence |
|---|---|---|
| PNG → PDF | **PASS** | real `QueueScheduler` run → valid PDF 1.7 written to custom dir |
| PDF → PNG | **PASS** | rendered via bundled arm64 dylib → valid 417×417 PNG |
| PDF → JPEG | **PASS** | valid JFIF JPEG (note: format key is `"jpg"`; `"jpeg"` is rejected by design, same as Windows) |
| Multi-page PDF | **PASS** | 3-page PDF built from images → 3 PNGs rendered |
| Unicode/space paths | **PASS** | `带 空格/测试 图片.png` → PDF conversion, `open`, `open -R` all succeeded |
| Custom output directory | **PASS** | all outputs landed in `~/Desktop/Moushift-Test`, never next to the input dir |
| Open file | **PASS** | `open <path>` executed via real `std::process::Command` path (same code as the command) |
| Reveal in Finder | **PASS** | `open -R <path>` executed, including Unicode path |
| History | **PASS** | terminal task inserted via real `TaskHistoryStore`, reopen-after-"restart" read it back; app writes to `~/Library/Application Support/moushift/history.sqlite` (not project dir / cwd / bundle) |
| Settings | **PASS** | `SettingsStore` write → reopen round trip (language/theme/history limit persisted); app writes `~/Library/Application Support/moushift/settings.json` |
| File selection dialog | **NOT TESTED** | requires GUI interaction; code path is `tauri-plugin-dialog`, platform stock |
| Drag & Drop | **NOT TESTED** | requires physical drag; implementation uses `getCurrentWebview().onDragDropEvent` with `dragDropEnabled: false` — the recommended Tauri macOS-safe pattern (custom handler instead of the WKWebView default, which is the historically crashy path) |

Conversions were driven through the **real backend pipeline** (`FileDetector`
→ `ConversionTask` → `QueueScheduler` → `TaskManager`) using a temporary
`src/bin/macprobe.rs` harness (removed after validation, not committed),
because headless GUI automation cannot reach the sandboxed WKWebView IPC.
The release `.app` itself was launched and its startup verified end-to-end
(log confirms scheduler init + pdfium resource resolution).

## Release Artifacts

- `src-tauri/target/release/bundle/macos/Moushift.app` (arm64, adhoc-signed)
- `src-tauri/target/release/bundle/dmg/Moushift_0.2.0_aarch64.dmg` (20 MB)

## Release Readiness

**READY** (with two non-code caveats)

No release-blocking macOS issues remain. Caveats for an actual public release:

1. **Adhoc signature** — expected without an Apple Developer ID on this
   machine; first launch on another Mac requires right-click → Open. Notarization
   is a CI/signing task, not a code blocker.
2. **Intel Macs** — this machine is arm64, so only the aarch64 artifact was
   validated. `bundle.targets: "all"` produced the native build; a universal
   or x86_64 build would additionally need the `pdfium-mac-x64` dylib and a
   universal-binary lipo step. Not blocking Apple Silicon release.
