use std::env;
use std::path::PathBuf;

fn main() {
    tauri_build::build();

    // Copy the bundled PDFium runtime next to the built executable so both
    // `cargo run`, `tauri dev` and `cargo test` can find it without any
    // network access at runtime. The same file is also shipped inside the
    // installer bundle via `bundle.resources` in tauri.conf.json.
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let source = manifest_dir
        .join("resources")
        .join(pdfium_resource_relpath());
    if source.is_file() {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        // OUT_DIR = <target>/<profile>/build/<pkg-hash>/out  ->  <target>/<profile>
        let profile_dir = out_dir
            .ancestors()
            .nth(3)
            .expect("OUT_DIR should sit inside the target/profile directory");
        let dest = profile_dir.join(pdfium_platform_library_name());
        if !dest.exists() || std::fs::metadata(&dest).unwrap().len() != source.metadata().unwrap().len() {
            std::fs::copy(&source, &dest).expect("failed to copy the pdfium library next to the executable");
        }
    } else {
        println!(
            "cargo:warning=no bundled pdfium library at {}; PDF tests and runtime will be unavailable",
            source.display()
        );
    }
    println!("cargo:rerun-if-changed=resources/pdfium.dll");
    println!("cargo:rerun-if-changed=resources/macos/libpdfium.dylib");
    println!("cargo:rerun-if-changed=resources/pdfium-LICENSE.txt");
}

/// Path of the bundled pdfium library inside `resources/`, per build-target
/// platform. `CARGO_CFG_TARGET_OS` is the target OS (honours cross-compiles).
fn pdfium_resource_relpath() -> &'static str {
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "macos/libpdfium.dylib",
        _ => "pdfium.dll",
    }
}

/// File name the pdfium library must have next to the executable on the
/// build-target platform (mirrors pdfium-render's platform library name).
fn pdfium_platform_library_name() -> &'static str {
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "libpdfium.dylib",
        Ok("windows") => "pdfium.dll",
        _ => "libpdfium.so",
    }
}
