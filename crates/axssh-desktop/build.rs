use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    println!("cargo:rerun-if-env-changed=AXSSH_BUILD_REVISION");
    for path in [
        "assets/os-icons/ui/folder/material-symbols-folder.svg",
        "assets/ion/terminal_icon.svg",
        "assets/ion/terminal_icon_all_formats/terminal_icon_256.png",
        "assets/ion/terminal_icon_all_formats/terminal_icon.ico",
        "assets/ion/terminal_icon_all_formats/terminal_icon.icns",
        "packaging/windows/axssh.rc",
    ] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }

    let revision = std::env::var("AXSSH_BUILD_REVISION")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 64
                && value.chars().all(|character| {
                    character.is_ascii_alphanumeric() || "._+-".contains(character)
                })
        })
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=AXSSH_BUILD_REVISION={revision}");

    let resource_file = if matches!(env::var("TARGET"), Ok(target) if target.contains("windows")) {
        let icon_path = root.join("assets/ion/terminal_icon_all_formats/terminal_icon.ico");
        assert!(
            icon_path.is_file(),
            "Windows application icon is missing: {}",
            icon_path.display()
        );
        let icon_path = icon_path.to_string_lossy().replace('\\', "\\\\");
        let resource_file =
            PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is missing")).join("axssh.rc");
        fs::write(&resource_file, format!("1 ICON \"{icon_path}\"\n")).unwrap_or_else(|error| {
            panic!(
                "failed to write generated Windows resource file {}: {error}",
                resource_file.display()
            )
        });
        resource_file
    } else {
        root.join("packaging/windows/axssh.rc")
    };

    embed_resource::compile(resource_file, embed_resource::NONE)
        .manifest_optional()
        .expect("failed to embed the Windows application icon");
}
