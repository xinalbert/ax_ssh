//! Shared desktop file association and launch checks.
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn open_regular_file(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).context("cannot inspect file")?;
    anyhow::ensure!(metadata.is_file(), "path is no longer a regular file");
    let path = terminal_file_for_open(path)?;
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    anyhow::ensure!(
        !matches!(
            extension.to_ascii_lowercase().as_str(),
            "pkg"
                | "mpkg"
                | "dmg"
                | "reg"
                | "jar"
                | "appref-ms"
                | "application"
                | "appinstaller"
                | "msix"
                | "appx"
        ),
        "file is an installer or launcher"
    );
    open::that_detached(path).context("cannot open file in its default application")
}

pub(crate) fn terminal_file_for_open(path: &Path) -> Result<PathBuf> {
    let resolved = fs::canonicalize(path).context("terminal file path is unavailable")?;
    let metadata = fs::metadata(&resolved).context("cannot inspect terminal file path")?;
    if !metadata.is_file() && !metadata.is_dir() {
        bail!("file link requires a regular file or directory");
    }
    let extension = resolved
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "app" | "desktop" | "command" | "workflow" | "lnk" | "url" | "scf"
    ) {
        bail!("file link points to an application or shortcut");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
            bail!("file link points to an executable");
        }
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(
            resolved.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        ) {
            bail!("file link requires a local drive path");
        }
        if matches!(
            extension.as_str(),
            "exe"
                | "com"
                | "bat"
                | "cmd"
                | "msi"
                | "msp"
                | "ps1"
                | "hta"
                | "vbs"
                | "vbe"
                | "js"
                | "jse"
                | "wsf"
                | "wsh"
                | "pif"
                | "scr"
                | "cpl"
        ) {
            bail!("file link points to an executable");
        }
    }
    Ok(resolved)
}
