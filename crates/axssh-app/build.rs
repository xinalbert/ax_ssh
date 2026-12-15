use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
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
    fs::create_dir_all(destination).unwrap_or_else(|error| {
        panic!(
            "failed to create generated Slint translations {}: {error}",
            destination.display()
        )
    });

    let mut bundled_locales = HashSet::new();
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
        let locale_name = locale.file_name();
        let messages = destination.join(&locale_name).join("LC_MESSAGES");
        bundled_locales.insert(locale_name);
        let generated_catalog = messages.join(concat!(env!("CARGO_PKG_NAME"), ".po"));
        let content = fs::read(&catalog).unwrap_or_else(|error| {
            panic!(
                "failed to read translation catalog {}: {error}",
                catalog.display()
            )
        });
        // Slint registers the bundle and its catalogs as Cargo inputs. Preserve
        // their timestamps when the source translations have not changed.
        match fs::read(&generated_catalog) {
            Ok(existing) if existing == content => continue,
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => panic!(
                "failed to read generated Slint translation catalog {}: {error}",
                generated_catalog.display()
            ),
        }
        fs::create_dir_all(&messages).unwrap_or_else(|error| {
            panic!(
                "failed to create Slint translation directory {}: {error}",
                messages.display()
            )
        });
        fs::write(&generated_catalog, content).unwrap_or_else(|error| {
            panic!(
                "failed to write generated Slint translation catalog {}: {error}",
                generated_catalog.display()
            )
        });
    }

    for locale in fs::read_dir(destination).unwrap_or_else(|error| {
        panic!(
            "failed to read generated Slint translations {}: {error}",
            destination.display()
        )
    }) {
        let locale = locale.unwrap_or_else(|error| {
            panic!("failed to read generated Slint translation locale: {error}")
        });
        if bundled_locales.contains(&locale.file_name()) {
            continue;
        }
        let path = locale.path();
        let kind = locale.file_type().unwrap_or_else(|error| {
            panic!(
                "failed to inspect generated Slint translation locale {}: {error}",
                path.display()
            )
        });
        let result = if kind.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        result.unwrap_or_else(|error| {
            panic!(
                "failed to remove obsolete Slint translation locale {}: {error}",
                path.display()
            )
        });
    }
}
