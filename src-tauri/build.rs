use std::env;
use std::path::PathBuf;

fn main() {
    tauri_build::build();

    // Copy the bundled PDFium runtime next to the built executable so both
    // `cargo run`, `tauri dev` and the Release exe can find it without any
    // network access at runtime. The same file is also shipped inside the
    // installer bundle via `bundle.resources` in tauri.conf.json.
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let source = manifest_dir.join("resources").join("pdfium.dll");
    if source.is_file() {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        // OUT_DIR = <target>/<profile>/build/<pkg-hash>/out  ->  <target>/<profile>
        let profile_dir = out_dir
            .ancestors()
            .nth(3)
            .expect("OUT_DIR should sit inside the target/profile directory");
        let dest = profile_dir.join("pdfium.dll");
        if !dest.exists() || std::fs::metadata(&dest).unwrap().len() != source.metadata().unwrap().len() {
            std::fs::copy(&source, &dest).expect("failed to copy pdfium.dll next to the executable");
        }
    }
    println!("cargo:rerun-if-changed=resources/pdfium.dll");
    println!("cargo:rerun-if-changed=resources/pdfium-LICENSE.txt");
}
