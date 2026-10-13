# Moushift 🐭

A fast, friendly desktop file converter for images, PDFs, documents, audio,
video, and archives.

> Drop in a file and switch formats in one click.

Moushift is a **local-first** desktop app. Your files never leave your
machine — no accounts, no cloud, no telemetry, no online conversion services.

## Current features (V0.2)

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
- **Local-first & offline**: the PDF engine (`pdfium.dll`) ships inside the
  app bundle — no downloads at first run, no network during conversion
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

## Screenshots

*Coming soon.*

## Tech stack

| Layer    | Choice                                  |
| -------- | --------------------------------------- |
| Desktop  | [Tauri 2](https://tauri.app) (Rust)     |
| Frontend | React 19 + TypeScript + Vite            |
| Styling  | Tailwind CSS v4                         |
| Images   | [`image`](https://crates.io/crates/image) (pure Rust, no ImageMagick) |
| PDF      | [`pdfium-render`](https://crates.io/crates/pdfium-render) (PDFium, bundled `pdfium.dll`) + [`lopdf`](https://crates.io/crates/lopdf) (pure-Rust PDF tools) |
| Logging  | `log` + `env_logger` (stderr)           |

## PDF engine & distribution

Moushift renders PDFs with **PDFium** (the PDF library used by Google
Chromium), loaded at runtime through `libloading`:

- The prebuilt `pdfium.dll` (Windows x64) lives in
  `src-tauri/resources/pdfium.dll` (sourced from the official
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
  release `chromium/7881`; PDFium itself is Apache-2.0 / BSD-3-Clause).
- `src-tauri/build.rs` copies it next to the compiled executable for dev and
  Release, and `tauri.conf.json` ships it inside the installer bundle via
  `bundle.resources`.
- The app resolves the library from the resource directory, the executable
  directory, or a fallback search — it never downloads anything at runtime.
- PDF **merge / split / extract / rotate / create** are implemented with
  `lopdf` (pure Rust, MIT), so those tools work even if the DLL were missing.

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
  conversion/             registry, manager, task, result
    converters/           image_converter, pdf_converter
  files/                  detector (FileDetector), output (OutputManager)
  pdf/                    PDF module
    runtime.rs            pdfium.dll location + lazy bind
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
npm install
npm run tauri dev
```

## Build

```bash
npm run tauri build
```

The installer/bundle lands in `src-tauri/target/release/bundle/`.

> Tip for low-memory machines: limit parallel Rust compilation with
> `CARGO_BUILD_JOBS=2` (the dev profile already strips dependency debuginfo).

## Testing

```bash
cd src-tauri
cargo test        # unit + end-to-end conversion and PDF tool tests
cd ..
npm run build     # type-check + frontend build
```

## Roadmap

- **V0.1** ✅ — Image conversion
- **V0.2** ✅ — PDF conversion and PDF tools
- **V0.3** — Batch conversion / task workflow
- **V0.4** — Office conversion
- **V0.5** — Audio / Video conversion
- **V0.6** — OCR
- **V0.7** — Advanced PDF tools

## License

MIT
