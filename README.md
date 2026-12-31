# Moushift 🐭

A fast, friendly desktop file converter for images, PDFs, documents, audio,
video, and archives.

> Drop in a file and switch formats in one click.

Moushift is a **local-first** desktop app. Your files never leave your
machine — no accounts, no cloud, no telemetry, no online conversion services.

**Current version:** 0.3.0 — see [v0.3.0 release notes](docs/releases/v0.3.0.md).

## Current features (v0.3.0)

- **Image conversion** between PNG, JPG, JPEG, WEBP and BMP
  - e.g. `PNG → JPG`, `JPG → WEBP`, `WEBP → PNG`, `BMP → JPG`
- **PDF conversion**
  - `PDF → PNG` / `PDF → JPG` with real PDFium rendering (150 dpi standard,
    300 dpi high) and optional page ranges (`1`, `1-3`, `1,3,5`, `3,1,2`)
  - `Images → PDF` (single or many images — one page per image, pages keep
    their exact order and aspect ratio)
- **PDF Tools**
  - **Merge PDFs** (order = the order shown in the UI list)
  - **Split PDF** (every page, or a page range)
  - **Extract Pages** (in the user's specified order)
  - **Rotate Pages** (90/180/270, all pages or a range) — done by editing the
    page rotation so text, vectors, fonts and searchability are preserved
- **Batch task workflow**
  - Bounded-concurrency queue (`QueueScheduler`), task list, live progress
    updates, and cooperative cancellation
  - Persistent SQLite task history and settings (concurrency, history retention,
    output directory, language, and theme)
- **Cross-platform desktop support**
  - Windows x64: bundled `pdfium.dll`, WebView2 bootstrapper, open file and
    reveal in Explorer
  - macOS 13+ on Apple Silicon (arm64): bundled `libpdfium.dylib`,
    `open` / `open -R`, and `.app` / DMG packaging
  - Unicode, spaces, and special characters in file paths
  - Intel macOS is not supported yet
- **Local-first & offline**: the PDF engine ships inside the app bundle — no
  downloads at first run, no network during conversion
- Drag & drop **and** native file picker (single + multi-file lists)
- Automatic file detection (extension **+ content magic bytes**, incl. `%PDF-`)
- Target formats are always queried from the conversion registry — never hardcoded
- Transparent PNG/WEBP → JPEG (and PDF pages) composite onto a **white**
  background (no black artifacts)
- Safe output naming: never overwrites; writes `photo (1).png`,
  `report - 1 (1).png`, …
- Password-protected PDFs are detected and rejected with a friendly message
- English + 中文 interface, Light/Dark themes

Office, audio, video, archives and OCR are **recognized** (so dropping one
shows a friendly "coming soon" message instead of an error) but not yet
implemented.

## Platform support

| Platform | Status | PDFium runtime |
| --- | --- | --- |
| Windows x64 | Supported — v0.3.0 CI build, tests, MSI/NSIS packaging, and PDFium runtime validated | `pdfium.dll` |
| macOS 13+ arm64 (Apple Silicon) | Supported — v0.3.0 arm64 CI build, tests, PDFium runtime, and `.app`/DMG packaging validated; real-device acceptance pending | `libpdfium.dylib` |
| Intel macOS (x86_64) | Not supported yet | — |
| Linux / Windows ARM64 | Not supported yet | — |

> macOS arm64 support (bundled `libpdfium.dylib`, `open` / `open -R`,
> `.app` + DMG packaging) is validated by the v0.3.0 cross-platform CI
> workflow (`.github/workflows/build.yml`). CI verifies the arm64
> architecture, bundled PDFium runtime loading, bundle metadata, and DMG
> structure. Installation and interactive GUI acceptance on a physical Apple
> Silicon Mac remain pending.

## Screenshots

*Coming soon.*

## Tech stack

| Layer    | Choice                                  |
| -------- | --------------------------------------- |
| Desktop  | [Tauri 2](https://tauri.app) (Rust)     |
| Frontend | React 19 + TypeScript + Vite            |
| Styling  | Tailwind CSS v4                         |
| Images   | [`image`](https://crates.io/crates/image) (pure Rust, no ImageMagick) |
| PDF      | [`pdfium-render`](https://crates.io/crates/pdfium-render) (PDFium, bundled `pdfium.dll` / `libpdfium.dylib`) + [`lopdf`](https://crates.io/crates/lopdf) (pure-Rust PDF tools) |
| Logging  | `log` + `env_logger` (stderr)           |

## PDF engine & distribution

Moushift renders PDFs with **PDFium** (the PDF library used by Google
Chromium), loaded at runtime through `libloading`:

- Windows x64 uses the prebuilt `pdfium.dll` in
  `src-tauri/resources/pdfium.dll` (from the official
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
  release `chromium/7881`).
- macOS arm64 uses the prebuilt `libpdfium.dylib` in
  `src-tauri/resources/macos/libpdfium.dylib` (from the `chromium/8035`
  arm64 artifact). PDFium itself is Apache-2.0 / BSD-3-Clause.
- `src-tauri/build.rs` copies only the current target platform's library next
  to the compiled executable for dev, test, and release builds. Tauri 2 merges
  the platform-specific `src-tauri/tauri.windows.conf.json` or
  `src-tauri/tauri.macos.conf.json` with `tauri.conf.json`, so each bundle ships
  only its own runtime (`resources/pdfium.dll` on Windows and
  `MacOS/libpdfium.dylib` under `Contents/Resources` on macOS).
- The app resolves the library from the resource directory, the executable
  directory, or a fallback search — it never downloads anything at runtime.
- PDF **merge / split / extract / rotate / create** are implemented with
  `lopdf` (pure Rust, MIT), so those tools work even if the PDFium runtime is
  unavailable.

## Project layout

```
src/                      React UI
  components/             Header, FileDropZone, ConversionPanel, PdfTools, FileList, …
  hooks/                  useFileSelection, useConversion, useFileList
  i18n/                   en + zh-CN
  lib/                    tauri.ts (invoke wrappers), theme.ts, format.ts
  types/                  conversion.ts

src-tauri/src/            Rust backend
  commands/               Tauri command entry points (conversion + pdf tools)
  conversion/             registry, manager, task, queue scheduler, history
    converters/           image_converter, pdf_converter
  files/                  detector (FileDetector), output (OutputManager)
  pdf/                    PDF module
    runtime.rs            platform PDFium location + lazy bind
    page_range.rs         unified page-range parser
    renderer.rs           PDF → PNG/JPG (PDFium)
    creator.rs            images → PDF (lopdf)
    merger.rs             merge PDFs
    splitter.rs           split PDFs
    extractor.rs          extract pages
    rotator.rs            rotate pages (page /Rotate only)
  errors/                 AppError with stable codes
```

Architecture notes: the UI never calls a converter directly. Files are detected
(`FileDetector`), capabilities are answered by the `ConversionRegistry`, the
`ConverterManager` routes a `ConversionTask` to the right `Converter`, and the
`OutputManager` owns safe output paths. Adding a new converter is a matter of
implementing the `Converter` trait and registering it — no UI rewrite needed.

## Development

Prerequisites: [Node.js 18+](https://nodejs.org) and the
[Rust toolchain](https://rustup.rs). On Windows, [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)
is required (usually preinstalled).

```bash
npm ci
npm run tauri dev
```

## Build

Run the build on the target operating system; cross-platform bundles are not
produced by this repository's current configuration.

```bash
npm ci
npm run tauri build
```

The installer/bundle lands in `src-tauri/target/release/bundle/`. Windows
builds produce the x64 MSI/NSIS installers with `pdfium.dll`; macOS arm64
builds produce the `.app` and DMG with `libpdfium.dylib`. Intel macOS builds
are not supported yet.

### CI

`.github/workflows/build.yml` runs on `workflow_dispatch`, on pull requests
to `main`, and on pushes to `main`. It builds and tests two targets in
parallel — `windows-2022` (`x86_64-pc-windows-msvc`) and `macos-15`
(`aarch64-apple-darwin`, with a `uname -m` guard that fails unless the runner
is `arm64`) — then uploads `Moushift-<version>-Windows-x64` (MSI, NSIS EXE,
`SHA256SUMS.txt`) and `Moushift-<version>-macOS-arm64` (DMG, APP ZIP,
`SHA256SUMS.txt`) as workflow artifacts with 14-day retention. The workflow
uses `permissions: contents: read`, never creates a GitHub Release, and
never signs with a Developer ID certificate or notarizes.

### Release & signing status

- **Windows x64**: the MSI and NSIS installers are built but **not
  code-signed** (no Authenticode certificate is configured), so Windows
  SmartScreen/UAC may warn on first run.
- **macOS arm64**: no Developer ID certificate or notarization is
  configured. Builds without a signing identity are ad-hoc signed (or
  unsigned); `hardenedRuntime` is enabled for when a signing identity is
  supplied. First launch on another Mac may require right-click → Open.
- **WebView2**: the Windows installers use `embedBootstrapper` with
  `/silent`. If WebView2 is already installed the bootstrapper is skipped;
  otherwise the embedded online bootstrapper runs and needs network access.
  This is not an offline WebView2 installer.

See [docs/releases/v0.3.0.md](docs/releases/v0.3.0.md) for installer
selection, SHA256 verification, and known issues.

> Tip for low-memory machines: limit parallel Rust compilation with
> `CARGO_BUILD_JOBS=2` (the dev profile already strips dependency debuginfo).

## Testing

```bash
npm ci
npm run build
cd src-tauri
cargo fmt --all -- --check
cargo check --locked
cargo test --locked   # unit + end-to-end conversion and PDF tool tests
cargo clippy --all-targets --all-features --locked
```

## Roadmap

- **V0.1** ✅ — Image conversion
- **V0.2** ✅ — PDF conversion and PDF tools
- **V0.3.0** 🚧 — Batch conversion / task workflow, history, settings, and Windows + macOS arm64 build targets (release preparation)
- **V0.4** — Office conversion
- **V0.5** — Audio / Video conversion
- **V0.6** — OCR
- **V0.7** — Advanced PDF tools

## Release notes

- [v0.3.0](docs/releases/v0.3.0.md)
- [v0.2.0](RELEASE_NOTES_v0.2.0.md)

## License

MIT
