use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use uuid::Uuid;

use super::{MAX_CONFIG_FILE_BYTES, SessionStore, WorkspaceSnapshot};

/// Private persistence boundary for the versioned session store and vault files.
#[derive(Clone, Debug)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("com", "axsoft", "ax_ssh")
            .context("cannot determine the platform config directory")?;
        Ok(dirs.config_dir().join("sessions.json"))
    }

    pub fn load(&self) -> Result<SessionStore> {
        if !self.path.exists() {
            return Ok(SessionStore::default());
        }
        let file = File::open(&self.path)
            .with_context(|| format!("failed to open {}", self.path.display()))?;
        let metadata = file
            .metadata()
            .with_context(|| format!("failed to inspect {}", self.path.display()))?;
        if metadata.len() > MAX_CONFIG_FILE_BYTES as u64 {
            anyhow::bail!(
                "session store {} exceeds the {} byte limit",
                self.path.display(),
                MAX_CONFIG_FILE_BYTES
            );
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take((MAX_CONFIG_FILE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .with_context(|| format!("failed to read {}", self.path.display()))?;
        if bytes.len() > MAX_CONFIG_FILE_BYTES {
            anyhow::bail!(
                "session store {} exceeds the {} byte limit",
                self.path.display(),
                MAX_CONFIG_FILE_BYTES
            );
        }
        serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid session store {}", self.path.display()))
    }

    pub fn save(&self, store: &SessionStore) -> Result<()> {
        store
            .validate()
            .context("session store validation failed")?;
        let bytes = serde_json::to_vec_pretty(store).context("failed to encode session store")?;
        if bytes.len() > MAX_CONFIG_FILE_BYTES {
            anyhow::bail!("encoded session store exceeds the {MAX_CONFIG_FILE_BYTES} byte limit");
        }
        write_private_file_atomically(&self.path, &bytes)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn workspace_path(&self) -> PathBuf {
        self.path.with_file_name("workspace.json")
    }

    pub fn sftp_recovery_path(&self, tab_id: Uuid) -> PathBuf {
        self.path
            .with_file_name("sftp-recovery")
            .join(tab_id.to_string())
    }

    pub fn load_workspace(&self) -> Result<Option<WorkspaceSnapshot>> {
        let path = self.workspace_path();
        if !path.exists() {
            return Ok(None);
        }
        Self::load_workspace_file(&path).map(Some)
    }

    /// Load a user-selected workspace snapshot using the same bounded schema
    /// and file-size checks as the automatic startup snapshot.
    pub fn load_workspace_file(path: &Path) -> Result<WorkspaceSnapshot> {
        let file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let metadata = file
            .metadata()
            .with_context(|| format!("failed to inspect {}", path.display()))?;
        if metadata.len() > MAX_CONFIG_FILE_BYTES as u64 {
            anyhow::bail!(
                "workspace snapshot {} exceeds the {} byte limit",
                path.display(),
                MAX_CONFIG_FILE_BYTES
            );
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take((MAX_CONFIG_FILE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .with_context(|| format!("failed to read {}", path.display()))?;
        if bytes.len() > MAX_CONFIG_FILE_BYTES {
            anyhow::bail!(
                "workspace snapshot {} exceeds the {} byte limit",
                path.display(),
                MAX_CONFIG_FILE_BYTES
            );
        }
        let snapshot: WorkspaceSnapshot = serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid workspace snapshot {}", path.display()))?;
        snapshot
            .validate()
            .with_context(|| format!("invalid workspace snapshot {}", path.display()))?;
        Ok(snapshot)
    }

    pub fn save_workspace(&self, snapshot: &WorkspaceSnapshot) -> Result<()> {
        let bytes = encode_workspace_snapshot(snapshot)?;
        write_private_file_atomically(&self.workspace_path(), &bytes)
    }

    /// Save a user-selected workspace snapshot atomically.
    pub fn save_workspace_file(path: &Path, snapshot: &WorkspaceSnapshot) -> Result<()> {
        let bytes = encode_workspace_snapshot(snapshot)?;
        write_user_file_atomically(path, &bytes)
    }
}

fn encode_workspace_snapshot(snapshot: &WorkspaceSnapshot) -> Result<Vec<u8>> {
    snapshot
        .validate()
        .context("workspace snapshot validation failed")?;
    let bytes =
        serde_json::to_vec_pretty(snapshot).context("failed to encode workspace snapshot")?;
    if bytes.len() > MAX_CONFIG_FILE_BYTES {
        anyhow::bail!("encoded workspace snapshot exceeds the {MAX_CONFIG_FILE_BYTES} byte limit");
    }
    Ok(bytes)
}

/// Atomically write a user-selected snapshot without changing permissions on
/// an existing parent directory. The snapshot itself remains private.
fn write_user_file_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;
    write_file_contents_atomically(path, bytes, Some(parent))
}

pub fn write_private_file_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
        set_private_directory_permissions(parent)?;
    }
    write_file_contents_atomically(path, bytes, path.parent())
}

fn write_file_contents_atomically(path: &Path, bytes: &[u8], parent: Option<&Path>) -> Result<()> {
    write_file_contents_with_sync(path, bytes, parent, sync_parent_directory)
}

fn write_file_contents_with_sync(
    path: &Path,
    bytes: &[u8],
    parent: Option<&Path>,
    sync_parent: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    let (mut file, mut temporary) = create_private_temporary_file(path)?;
    set_private_file_permissions(temporary.path())?;
    // ReplaceFileW requires the replacement file handle to be closed first.
    let write_result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    write_result.with_context(|| format!("failed to write {}", temporary.path().display()))?;
    replace_file_atomically(temporary.path(), path).with_context(|| {
        format!(
            "failed to atomically replace {} with {}",
            path.display(),
            temporary.path().display()
        )
    })?;
    temporary.disarm();
    if let Some(parent) = parent {
        sync_parent(parent).with_context(|| {
            format!("failed to sync persistence directory {}", parent.display())
        })?;
    }
    Ok(())
}

fn create_private_temporary_file(path: &Path) -> Result<(File, TemporaryPath)> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .context("private persistence path must include a file name")?;
    for _ in 0..8 {
        let mut temporary_name = std::ffi::OsString::from(".");
        temporary_name.push(file_name);
        temporary_name.push(format!(".{}.tmp", Uuid::new_v4()));
        let temporary_path = parent.join(temporary_name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        match options.open(&temporary_path) {
            Ok(file) => {
                let metadata = match file.metadata() {
                    Ok(metadata) => metadata,
                    Err(error) => {
                        drop(file);
                        cleanup_temporary_file(&temporary_path);
                        return Err(error).with_context(|| {
                            format!("failed to inspect {}", temporary_path.display())
                        });
                    }
                };
                if !metadata.is_file() {
                    drop(file);
                    cleanup_temporary_file(&temporary_path);
                    anyhow::bail!(
                        "private persistence temporary path is not a regular file: {}",
                        temporary_path.display()
                    );
                }
                return Ok((file, TemporaryPath::new(temporary_path)));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to create {}", temporary_path.display()));
            }
        }
    }
    anyhow::bail!("failed to allocate a unique private persistence temporary file")
}

struct TemporaryPath {
    path: PathBuf,
    armed: bool,
}

impl TemporaryPath {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TemporaryPath {
    fn drop(&mut self) {
        if self.armed {
            cleanup_temporary_file(&self.path);
        }
    }
}

#[cfg(unix)]
fn set_private_directory_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    let metadata = fs::metadata(path)
        .with_context(|| format!("failed to inspect private directory {}", path.display()))?;
    if metadata.permissions().mode() & 0o7777 == 0o700 {
        return Ok(());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .with_context(|| format!("failed to restrict private directory {}", path.display()))
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .with_context(|| format!("failed to restrict private file {}", path.display()))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn sync_parent_directory(path: &Path) -> io::Result<()> {
    File::open(path).and_then(|directory| directory.sync_all())
}

#[cfg(not(unix))]
fn sync_parent_directory(_: &Path) -> io::Result<()> {
    Ok(())
}

fn cleanup_temporary_file(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(target: "ax_ssh::config::persistence", %error, "failed to clean up private persistence temporary file");
    }
}

#[cfg(not(target_os = "windows"))]
fn replace_file_atomically(temporary: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(temporary, destination)
}

#[cfg(target_os = "windows")]
fn replace_file_atomically(temporary: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;

    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW,
    };

    let temporary = temporary
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let destination_wide = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    // SAFETY: both paths are NUL-terminated UTF-16 buffers that remain alive
    // for the native call; the API does not retain either pointer.
    let replaced = unsafe {
        if destination.exists() {
            ReplaceFileW(
                destination_wide.as_ptr(),
                temporary.as_ptr(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            ) != 0
        } else {
            MoveFileExW(
                temporary.as_ptr(),
                destination_wide.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            ) != 0
        }
    };
    if replaced {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn directory_sync_failure_is_reported_after_atomic_publication() {
        let root = std::env::temp_dir().join(format!("axssh-sync-failure-{}", Uuid::new_v4()));
        fs::create_dir(&root).expect("fixture directory");
        let destination = root.join("sessions.json");
        fs::write(&destination, b"old").expect("original file");
        let error = write_file_contents_with_sync(&destination, b"new", Some(&root), |_| {
            Err(io::Error::other("injected directory sync failure"))
        })
        .expect_err("durability failure must not report success");
        assert!(format!("{error:#}").contains("injected directory sync failure"));
        assert_eq!(fs::read(&destination).expect("published file"), b"new");
        assert_eq!(fs::read_dir(&root).expect("fixture entries").count(), 1);
        fs::remove_dir_all(root).expect("fixture cleanup");
    }

    #[test]
    fn private_permission_failures_are_returned_with_context() {
        let missing = std::env::temp_dir().join(format!("axssh-missing-{}", Uuid::new_v4()));
        assert!(
            set_private_directory_permissions(&missing)
                .expect_err("missing directory")
                .to_string()
                .contains("inspect private directory")
        );
        assert!(
            set_private_file_permissions(&missing)
                .expect_err("missing file")
                .to_string()
                .contains("restrict private file")
        );
    }

    #[test]
    fn user_and_private_writes_keep_distinct_parent_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!("ax-ssh-permissions-{}", Uuid::new_v4()));
        for (directory, private) in [("export", false), ("config", true)] {
            let parent = root.join(directory);
            fs::create_dir_all(&parent).expect("create parent");
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o755))
                .expect("set original parent permissions");
            let destination = parent.join("workspace.json");
            fs::write(&destination, b"old").expect("create original destination");
            fs::set_permissions(&destination, fs::Permissions::from_mode(0o644))
                .expect("set original destination permissions");
            if private {
                write_private_file_atomically(&destination, b"new").expect("private write");
            } else {
                write_user_file_atomically(&destination, b"new").expect("user write");
            }
            assert_eq!(fs::read(&destination).expect("read destination"), b"new");
            assert_eq!(
                fs::metadata(&destination)
                    .expect("file metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(&parent)
                    .expect("parent metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                if private { 0o700 } else { 0o755 }
            );
            assert_eq!(fs::read_dir(&parent).expect("list parent").count(), 1);
        }
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn failed_atomic_replace_keeps_destination_and_removes_temporary_files() {
        let root = std::env::temp_dir().join(format!("ax-ssh-replace-failure-{}", Uuid::new_v4()));
        let destination = root.join("workspace.json");
        fs::create_dir_all(&destination).expect("create incompatible destination directory");
        fs::write(destination.join("keep"), b"unchanged").expect("create fixture");
        assert!(write_user_file_atomically(&destination, b"replacement").is_err());
        assert!(write_private_file_atomically(&destination, b"replacement").is_err());
        assert_eq!(
            fs::read(destination.join("keep")).expect("read fixture"),
            b"unchanged"
        );
        assert_eq!(fs::read_dir(&root).expect("list parent").count(), 1);
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn atomic_write_does_not_follow_the_legacy_tmp_symlink() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!("ax-ssh-atomic-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("test directory should be created");
        let destination = root.join("sessions.json");
        let victim = root.join("victim.json");
        let legacy_temporary = destination.with_extension("tmp");
        fs::write(&victim, b"unchanged").expect("victim fixture should be written");
        symlink(&victim, &legacy_temporary).expect("legacy temporary symlink should be created");

        write_private_file_atomically(&destination, b"new session data")
            .expect("atomic write should use a unique temporary file");

        assert_eq!(
            fs::read(&victim).expect("victim should remain readable"),
            b"unchanged"
        );
        assert_eq!(
            fs::read(&destination).expect("destination should be written"),
            b"new session data"
        );
        assert!(
            fs::symlink_metadata(&legacy_temporary)
                .expect("legacy symlink should remain present")
                .file_type()
                .is_symlink()
        );

        fs::remove_dir_all(root).expect("test directory should be removed");
    }
}
