# Moushift 🐭

A fast, friendly desktop file converter for images, PDFs, documents, audio,
video, and archives.

> 把文件丢给鼠鼠，一键换格式。

Moushift is a **local-first** desktop app. Your files never leave your
machine — no accounts, no cloud, no telemetry.

## Current features (V0.1)

- **Image conversion** between PNG, JPG, JPEG, WEBP and BMP
  - e.g. `PNG → JPG`, `JPG → WEBP`, `WEBP → PNG`, `BMP → JPG`
- Single-file conversion with a clean, extensible task pipeline
- Drag & drop **and** native file picker
- Automatic file detection (extension **+ content magic bytes**)
- Target formats are always queried from the conversion registry — never hardcoded
- Transparent PNG/WEBP → JPEG composites onto a **white** background (no black
  artifacts)
- Safe output naming: never overwrites; writes `photo (1).png`, `photo (2).png`, …
- English + 中文 interface, Light/Dark themes

PDF, Office, audio, video, archives and OCR are **recognized** (so dropping one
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
| Logging  | `log` + `env_logger` (stderr)           |

## Project layout

```
src/                      React UI
  components/             Header, FileDropZone, SelectedFileCard, ConversionPanel, …
  hooks/                  useFileSelection, useConversion
  i18n/                   en + zh-CN
  lib/                    tauri.ts (invoke wrappers), theme.ts, format.ts
  types/                  conversion.ts

src-tauri/src/            Rust backend
  commands/               Tauri command entry points
  conversion/             registry, manager, task, result
    converters/           image_converter (future: pdf/office/audio/video/…)
  files/                  detector (FileDetector), output (OutputManager)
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
cargo test        # unit + end-to-end conversion tests
cd ..
npm run build     # type-check + frontend build
```

## Roadmap

- **V0.1** — Image conversion (current)
- **V0.2** — PDF tools
- **V0.3** — Office conversion
- **V0.4** — Audio / Video conversion
- **V0.5** — Archives
- **V0.6** — OCR

## License

MIT
