use std::fs;
use std::path::{Path, PathBuf};

const UI_ENTRY: &str = "ui/app.slint";
const TRANSLATIONS_DIR: &str = "../../translations";

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is missing"),
    );
    let repository_root = manifest_dir
        .join("../..")
        .canonicalize()
        .expect("failed to locate AxSSH repository root");
    let repository_root = repository_root
        .to_str()
        .expect("AxSSH repository path is not valid UTF-8");
    println!("cargo:rustc-env=AXSSH_REPO_ROOT={repository_root}");

    let translations = manifest_dir.join(TRANSLATIONS_DIR);
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is missing"));
    let generated_translations = out_dir.join("slint-translations");
    prepare_translations(&translations, &generated_translations);
    println!("cargo:rerun-if-changed={}", translations.display());

    let slint_config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations(generated_translations)
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config(UI_ENTRY, slint_config).expect("failed to compile Slint UI");
}

fn prepare_translations(source: &Path, destination: &Path) {
    if destination.exists() {
        fs::remove_dir_all(destination).unwrap_or_else(|error| {
            panic!(
                "failed to clear generated Slint translations {}: {error}",
                destination.display()
            )
        });
    }

    for locale in fs::read_dir(source).unwrap_or_else(|error| {
        panic!(
            "failed to read Slint translation directory {}: {error}",
            source.display()
        )
    }) {
        let locale =
            locale.unwrap_or_else(|error| panic!("failed to read translation locale: {error}"));
        let catalog = locale.path().join("LC_MESSAGES/ax_ssh.po");
        if !catalog.is_file() {
            continue;
        }

        // Slint derives its bundled translation domain from the Cargo package name.
        let messages = destination.join(locale.file_name()).join("LC_MESSAGES");
        let generated_catalog = messages.join(concat!(env!("CARGO_PKG_NAME"), ".po"));
        fs::create_dir_all(&messages).unwrap_or_else(|error| {
            panic!(
                "failed to create Slint translation directory {}: {error}",
                messages.display()
            )
        });
        fs::copy(&catalog, &generated_catalog).unwrap_or_else(|error| {
            panic!(
                "failed to prepare Slint translation catalog {}: {error}",
                catalog.display()
            )
        });
    }
}
