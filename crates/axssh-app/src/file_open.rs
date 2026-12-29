//! Shared desktop file association and launch checks.
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn open_regular_file(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).context("cannot inspect file")?;
    anyhow::ensure!(metadata.is_file(), "path is no longer a regular file");
    let path = terminal_file_for_open(path)?;
    open_resolved(&path, None)
}

pub(crate) fn open_terminal_file(
    path: &Path,
    position: Option<crate::terminal_targets::SourcePosition>,
) -> Result<()> {
    open_resolved(&terminal_file_for_open(path)?, position)
}

fn open_resolved(
    path: &Path,
    position: Option<crate::terminal_targets::SourcePosition>,
) -> Result<()> {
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
    if let Some(position) = position
        && fs::metadata(path)
            .context("cannot inspect source file")?
            .is_file()
        && let Some(url) = source_url(path, position)
        && open::that(url.as_str()).is_ok()
    {
        return Ok(());
    }
    open::that_detached(path).context("cannot open file in its default application")
}

fn source_url(path: &Path, position: crate::terminal_targets::SourcePosition) -> Option<String> {
    #[cfg(windows)]
    let drive_path = path
        .as_os_str()
        .to_str()?
        .strip_prefix(r"\\?\")
        .map(Path::new);
    #[cfg(windows)]
    let path = drive_path.unwrap_or(path);
    let file = url::Url::from_file_path(path).ok()?;
    if file.host().is_some() {
        return None;
    }
    let path = file.path();
    let drive_end = if cfg!(windows) { 3 } else { 0 };
    let (drive, path) = path.split_at_checked(drive_end)?;
    let path = path.replace(':', "%3A");
    Some(format!(
        "vscode://file{drive}{path}:{}:{}",
        position.line,
        position.column.unwrap_or(1),
    ))
}

pub(crate) fn terminal_file_for_open(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    anyhow::ensure!(
        is_local_drive_path(path),
        "file link requires a local drive path"
    );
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
        anyhow::ensure!(
            is_local_drive_path(&resolved),
            "file link requires a local drive path"
        );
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

#[cfg(windows)]
fn is_local_drive_path(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    ) && path.is_absolute()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_targets::SourcePosition;

    #[test]
    fn source_uri_encodes_filename_separately_from_position() {
        #[cfg(windows)]
        let path = Path::new(r"\\?\C:\project\a #%.rs");
        #[cfg(not(windows))]
        let path = Path::new("/project/a #?:.rs");
        let url = source_url(
            path,
            SourcePosition {
                line: 42,
                column: Some(7),
            },
        )
        .unwrap();
        #[cfg(windows)]
        assert_eq!(url, "vscode://file/C:/project/a%20%23%25.rs:42:7");
        #[cfg(not(windows))]
        assert_eq!(url, "vscode://file/project/a%20%23%3F%3A.rs:42:7");
    }
}
