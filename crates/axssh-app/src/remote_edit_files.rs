//! Private system-editor copies shared by both desktop frontends.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use uuid::Uuid;

use crate::local_file_identity::local_file_fingerprint;

pub(crate) const MAX_RETAINED_COPIES: usize = 128;

fn private_directory(path: &Path) -> Result<()> {
    fs::create_dir_all(path).context("cannot create private edit directory")?;
    let metadata = fs::symlink_metadata(path).context("cannot inspect edit directory")?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        anyhow::bail!("edit directory is not a regular directory");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .context("cannot protect edit directory")?;
    }
    Ok(())
}

pub(crate) fn create_copy(remote_path: &str, data: &[u8], max_bytes: u64) -> Result<PathBuf> {
    let root = ProjectDirs::from("com", "axsoft", "ax_ssh")
        .context("cannot determine edit cache directory")?
        .cache_dir()
        .join("sftp-edit");
    create_copy_in(&root, remote_path, data, max_bytes)
}

pub(crate) fn create_copy_in(
    root: &Path,
    remote_path: &str,
    data: &[u8],
    max_bytes: u64,
) -> Result<PathBuf> {
    // Serialize quota inspection/publication across this process's tabs.
    static CREATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _creation = CREATION_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|_| anyhow::anyhow!("edit cache creation lock poisoned"))?;
    if data.len() as u64 > max_bytes {
        anyhow::bail!("edit copy exceeds the size limit");
    }
    private_directory(root)?;
    let mut entries = fs::read_dir(root).context("cannot inspect retained edit copies")?;
    for _ in 0..MAX_RETAINED_COPIES {
        match entries.next() {
            Some(entry) => {
                entry.context("cannot inspect retained edit copy")?;
            }
            None => return write_copy(root, remote_path, data),
        }
    }
    anyhow::bail!(
        "edit cache holds {MAX_RETAINED_COPIES} copies; preserve needed files and clear old copies in {root:?}"
    )
}

fn write_copy(root: &Path, remote_path: &str, data: &[u8]) -> Result<PathBuf> {
    let original = remote_path
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .context("remote file name missing")?;
    // Preserve the extension and association, while replacing Windows-invalid
    // characters and avoiding reserved device basenames with a fixed prefix.
    let name: String = original
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let name = format!("edit-{}", name.trim_end_matches([' ', '.']));
    if name.len() > 240 {
        anyhow::bail!("remote name is too long for a local edit copy");
    }
    let folder = root.join(Uuid::new_v4().to_string());
    fs::create_dir(&folder).context("cannot create unique edit directory")?;
    private_directory(&folder)?;
    let path = folder.join(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options
            .open(&path)
            .context("cannot create local edit copy")?;
        file.write_all(data)
            .context("cannot write local edit copy")?;
        file.sync_all().context("cannot sync local edit copy")?;
        Ok::<_, anyhow::Error>(path.clone())
    })();
    if result.is_err() {
        remove_unused_copy(&path);
    }
    result
}

pub(crate) fn remove_unused_copy(path: &Path) {
    if let Some(folder) = path.parent()
        && let Err(error) = fs::remove_dir_all(folder)
    {
        tracing::warn!(%error, "cannot remove unused edit directory");
    }
}

pub(crate) fn open_read_copy(path: &Path, max_bytes: u64) -> Result<File> {
    let parent = path.parent().context("edit copy has no parent")?;
    let directory = fs::symlink_metadata(parent).context("cannot inspect local edit directory")?;
    let metadata = fs::symlink_metadata(path).context("cannot inspect local edit file")?;
    if directory.file_type().is_symlink()
        || !directory.is_dir()
        || metadata.file_type().is_symlink()
        || !metadata.is_file()
    {
        anyhow::bail!("local edit copy must remain a regular file in its original directory");
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file: File = options.open(path).context("cannot read local edit copy")?;
    let initial = file.metadata().context("cannot inspect opened edit copy")?;
    if !initial.is_file() || initial.file_type().is_symlink() || initial.len() > max_bytes {
        anyhow::bail!("local edit copy is not a regular file within the {max_bytes}-byte limit");
    }
    Ok(file)
}

pub(crate) fn read_copy(path: &Path, max_bytes: u64) -> Result<Vec<u8>> {
    read_open_copy(open_read_copy(path, max_bytes)?, max_bytes)
}

pub(crate) fn read_open_copy(mut file: File, max_bytes: u64) -> Result<Vec<u8>> {
    let initial = file
        .metadata()
        .context("cannot inspect edit file before reading")?;
    // An external editor may grow the file after open_read_copy validated it.
    // Recheck before reserving memory, as well as after the bounded read.
    if initial.len() > max_bytes {
        anyhow::bail!("local edit copy exceeds the {max_bytes}-byte edit limit");
    }
    let before = local_file_fingerprint(&file)?;
    let mut data = Vec::with_capacity(initial.len() as usize);
    (&mut file)
        .take(max_bytes + 1)
        .read_to_end(&mut data)
        .context("cannot read saved edit copy")?;
    if data.len() as u64 != initial.len()
        || data.len() as u64 > max_bytes
        || before != local_file_fingerprint(&file)?
    {
        anyhow::bail!("local edit copy changed while reading; save again or retry upload");
    }
    Ok(data)
}
