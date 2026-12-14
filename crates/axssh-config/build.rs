use std::path::PathBuf;

#[path = "build/languages.rs"]
mod languages;

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is missing"),
    );
    let translations = manifest_dir.join("../../translations");
    println!("cargo:rerun-if-changed={}", translations.display());

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is missing"));
    languages::generate(&translations, &out_dir)
        .expect("failed to generate bundled language registry");
}
