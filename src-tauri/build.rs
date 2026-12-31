use std::env;
use std::path::PathBuf;

fn main() {
    tauri_build::build();

    // Copy the bundled PDFium runtime next to the built executable so both
    // `cargo run`, `tauri dev` and `cargo test` can find it without any
    // network access at runtime. The same file is also shipped inside the
    // installer bundle via the platform-specific `bundle.resources` config.
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if let Some(resource_relpath) = pdfium_resource_relpath(&target_os) {
        let source = manifest_dir.join("resources").join(resource_relpath);
        if source.is_file() {
            let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
            // Cargo's build-script OUT_DIR layout has changed across releases
            // (for example `<target>/<profile>/build/<pkg>/<hash>/out`), so
            // locate the profile directory by name instead of assuming depth.
            let profile = env::var("PROFILE").expect("Cargo should set PROFILE for build scripts");
            let profile_dir = out_dir
                .ancestors()
                .find(|path| {
                    path.file_name().and_then(|name| name.to_str()) == Some(profile.as_str())
                })
                .unwrap_or_else(|| {
                    panic!("OUT_DIR should sit inside the Cargo profile directory `{profile}`")
                });
            let dest = profile_dir.join(pdfium_platform_library_name(&target_os));
            if !dest.exists()
                || std::fs::metadata(&dest).unwrap().len() != source.metadata().unwrap().len()
            {
                std::fs::copy(&source, &dest)
                    .expect("failed to copy the pdfium library next to the executable");
            }
        } else {
            println!(
                "cargo:warning=no bundled pdfium library at {}; PDF tests and runtime will be unavailable",
                source.display()
            );
        }
    } else {
        println!("cargo:warning=Moushift only bundles the PDFium runtime for Windows and macOS");
    }
    println!("cargo:rerun-if-changed=resources/pdfium.dll");
    println!("cargo:rerun-if-changed=resources/macos/libpdfium.dylib");
    println!("cargo:rerun-if-changed=resources/pdfium-LICENSE.txt");
}

/// Path of the bundled pdfium library inside `resources/`, per build-target
/// platform. `CARGO_CFG_TARGET_OS` is the target OS (honours cross-compiles).
fn pdfium_resource_relpath(target_os: &str) -> Option<&'static str> {
    match target_os {
        "windows" => Some("pdfium.dll"),
        "macos" => Some("macos/libpdfium.dylib"),
        _ => None,
    }
}

/// File name the pdfium library must have next to the executable on the
/// build-target platform (mirrors pdfium-render's platform library name).
fn pdfium_platform_library_name(target_os: &str) -> &'static str {
    match target_os {
        "windows" => "pdfium.dll",
        "macos" => "libpdfium.dylib",
        _ => "libpdfium.so",
    }
}
