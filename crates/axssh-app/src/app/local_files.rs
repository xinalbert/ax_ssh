pub(super) use crate::sftp_uploads::{PreparedLocalUpload, discover_local_uploads_streaming};

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use ax_ssh::terminal::{FileHyperlink, ShellDirectory};
use directories::UserDirs;

/// Resolve a file URI supplied by a local PTY. No name lookup is performed.
pub(super) fn terminal_file_path(link: &FileHyperlink) -> Option<PathBuf> {
    if !link.host.is_empty()
        && !link.matches_host("localhost")
        && !local_hostname().is_some_and(|host| link.matches_host(host))
    {
        return None;
    }
    #[cfg(windows)]
    let path = PathBuf::from(windows_file_uri_drive_path(&link.path)?);
    #[cfg(unix)]
    let path = PathBuf::from(&link.path);
    path.is_absolute().then_some(path)
}

#[cfg(windows)]
fn windows_file_uri_drive_path(path: &str) -> Option<&str> {
    let drive_path = path.strip_prefix('/')?;
    let (drive, rest) = drive_path.split_once(":/")?;
    (drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() && !rest.contains([':', '\\']))
        .then_some(drive_path)
}

/// Resolve a printed path from a local PTY against its reported working directory.
pub(super) fn terminal_printed_path(path: &str, directory: &ShellDirectory) -> Option<PathBuf> {
    let path = Path::new(path);
    let reported_directory = match directory {
        ShellDirectory::Reported { host, path } => {
            if !host.is_empty()
                && directory.path_for_host("localhost").is_none()
                && !local_hostname().is_some_and(|local| directory.path_for_host(local).is_some())
            {
                return None;
            }
            Some(path.as_str())
        }
        ShellDirectory::Unreported => None,
        ShellDirectory::Unavailable => return None,
    };

    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    if path.has_root() {
        return None;
    }
    let directory = reported_directory?;
    #[cfg(windows)]
    let directory = windows_file_uri_drive_path(directory).unwrap_or(directory);
    let directory = Path::new(directory);
    directory.is_absolute().then(|| directory.join(path))
}

fn local_hostname() -> Option<&'static str> {
    static HOST: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    HOST.get_or_init(read_local_hostname).as_deref()
}

#[cfg(unix)]
fn read_local_hostname() -> Option<String> {
    let mut bytes = [0u8; 1024];
    // SAFETY: The writable byte buffer remains valid for the length passed to gethostname.
    if unsafe { libc::gethostname(bytes.as_mut_ptr().cast(), bytes.len()) } != 0 {
        return None;
    }
    let end = bytes.iter().position(|&byte| byte == 0)?;
    std::str::from_utf8(&bytes[..end]).ok().map(str::to_owned)
}

#[cfg(windows)]
fn read_local_hostname() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

pub(super) fn open_terminal_file(path: &Path) -> Result<()> {
    let path = terminal_file_for_open(path)?;
    open::that_detached(path).context("cannot open terminal file path")
}

pub(super) fn open_downloaded_terminal_file(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).context("cannot inspect downloaded file")?;
    anyhow::ensure!(
        metadata.is_file(),
        "downloaded path is no longer a regular file"
    );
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
        "downloaded file is an installer or launcher"
    );
    open::that_detached(path).context("cannot open downloaded terminal file")
}

fn terminal_file_for_open(path: &Path) -> Result<PathBuf> {
    let resolved = fs::canonicalize(path).context("terminal file path is unavailable")?;
    let metadata = fs::metadata(&resolved).context("cannot inspect terminal file path")?;
    if !metadata.is_file() && !metadata.is_dir() {
        bail!("terminal file link requires a regular file or directory");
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
        bail!("terminal file link points to an application or shortcut");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
            bail!("terminal file link points to an executable");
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
            bail!("terminal file link requires a local drive path");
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
            bail!("terminal file link points to an executable");
        }
    }
    Ok(resolved)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LocalDirectoryEntry {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) is_dir: bool,
    pub(super) is_symlink: bool,
    pub(super) size: u64,
    pub(super) modified: Option<SystemTime>,
    fingerprint: Option<LocalFileFingerprint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LocalFileFingerprint {
    length: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(windows)]
    volume_serial: u32,
    #[cfg(windows)]
    file_index: u64,
}

#[derive(Debug)]
pub(super) struct ValidatedLocalFile {
    pub(super) file: File,
    pub(super) name: String,
}

pub(super) struct LocalDirectoryListing {
    pub(super) path: String,
    pub(super) entries: Vec<LocalDirectoryEntry>,
    pub(super) truncated: bool,
    pub(super) skipped_entries: usize,
}

pub(super) fn default_local_directory() -> String {
    if let Some(directories) = UserDirs::new() {
        return directories.home_dir().display().to_string();
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("/"))
        .display()
        .to_string()
}

pub(super) fn read_local_directory(path: &str) -> Result<LocalDirectoryListing> {
    let path = path.trim();
    if path.is_empty() || !is_safe_display_text(path) {
        bail!("local path is empty or contains a control character");
    }
    let resolved =
        fs::canonicalize(path).with_context(|| format!("cannot resolve local directory {path}"))?;
    if !resolved.is_dir() {
        bail!("local path is not a directory");
    }

    let entries = fs::read_dir(&resolved)
        .with_context(|| format!("cannot read local directory {}", resolved.display()))?;
    let mut listed = Vec::new();
    let mut skipped_entries = 0usize;

    for item in entries {
        let Ok(item) = item else {
            skipped_entries = skipped_entries.saturating_add(1);
            continue;
        };
        let name = item.file_name().to_string_lossy().to_string();
        if name.is_empty() || !is_safe_display_text(&name) {
            skipped_entries = skipped_entries.saturating_add(1);
            continue;
        }
        let path = item.path().display().to_string();
        if !is_safe_display_text(&path) {
            skipped_entries = skipped_entries.saturating_add(1);
            continue;
        }
        let file_type = match item.file_type() {
            Ok(file_type) => file_type,
            Err(_) => {
                skipped_entries = skipped_entries.saturating_add(1);
                continue;
            }
        };
        let metadata = match item.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                skipped_entries = skipped_entries.saturating_add(1);
                continue;
            }
        };
        let fingerprint = if file_type.is_file() {
            let file = match File::open(&path) {
                Ok(file) => file,
                Err(_) => {
                    skipped_entries = skipped_entries.saturating_add(1);
                    continue;
                }
            };
            match local_file_fingerprint(&file) {
                Ok(fingerprint) => Some(fingerprint),
                Err(_) => {
                    skipped_entries = skipped_entries.saturating_add(1);
                    continue;
                }
            }
        } else {
            None
        };

        listed.push(LocalDirectoryEntry {
            name,
            path,
            is_dir: file_type.is_dir(),
            is_symlink: file_type.is_symlink(),
            size: metadata.len(),
            modified: metadata.modified().ok(),
            fingerprint,
        });
    }

    listed.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(LocalDirectoryListing {
        path: resolved.display().to_string(),
        entries: listed,
        truncated: false,
        skipped_entries,
    })
}

pub(super) fn validate_local_file_for_open(
    directory: &str,
    entry: &LocalDirectoryEntry,
) -> Result<ValidatedLocalFile> {
    if entry.is_dir {
        bail!("local entry is a directory");
    }
    if entry.is_symlink {
        bail!("symbolic links cannot be opened from SFTP in this version");
    }

    let directory_path = Path::new(directory);
    let directory_metadata = fs::symlink_metadata(directory_path)
        .with_context(|| format!("cannot inspect local directory {directory}"))?;
    if directory_metadata.file_type().is_symlink() || !directory_metadata.is_dir() {
        bail!("local directory changed after it was listed");
    }
    let canonical_directory = fs::canonicalize(directory_path)
        .with_context(|| format!("cannot resolve local directory {directory}"))?;

    let entry_path = Path::new(&entry.path);
    if entry_path.parent() != Some(directory_path) {
        bail!("local entry is outside the current directory snapshot");
    }
    let entry_metadata = fs::symlink_metadata(entry_path)
        .with_context(|| format!("cannot inspect local file {}", entry.path))?;
    if entry_metadata.file_type().is_symlink() {
        bail!("local file became a symbolic link after it was listed");
    }
    if !entry_metadata.is_file() {
        bail!("local entry is no longer a regular file");
    }

    let file =
        File::open(entry_path).with_context(|| format!("cannot open local file {}", entry.path))?;
    let opened_metadata = file
        .metadata()
        .with_context(|| format!("cannot inspect opened local file {}", entry.path))?;
    let expected_fingerprint = entry
        .fingerprint
        .context("local file fingerprint was unavailable in the directory snapshot")?;
    if !opened_metadata.is_file() || local_file_fingerprint(&file)? != expected_fingerprint {
        bail!("local file changed after it was listed");
    }

    let canonical_entry = fs::canonicalize(entry_path)
        .with_context(|| format!("cannot resolve local file {}", entry.path))?;
    if canonical_entry.parent() != Some(canonical_directory.as_path()) {
        bail!("local file resolved outside the current directory snapshot");
    }
    Ok(ValidatedLocalFile {
        file,
        name: entry.name.clone(),
    })
}

pub(super) fn local_file_fingerprint(file: &File) -> Result<LocalFileFingerprint> {
    let metadata = file
        .metadata()
        .context("cannot inspect local file metadata")?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(LocalFileFingerprint {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };

        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` owns a valid Windows file handle for this call, and
        // `information` is initialized writable storage of the documented type.
        let succeeded =
            unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut information) != 0 };
        if !succeeded {
            return Err(std::io::Error::last_os_error())
                .context("cannot inspect Windows local file identity");
        }
        Ok(LocalFileFingerprint {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            volume_serial: information.dwVolumeSerialNumber,
            file_index: (u64::from(information.nFileIndexHigh) << 32)
                | u64::from(information.nFileIndexLow),
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok(LocalFileFingerprint {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
        })
    }
}

fn is_safe_display_text(value: &str) -> bool {
    !value.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn local_printed_paths_use_only_the_local_reported_directory() {
        #[cfg(unix)]
        let project_path = "/tmp/project";
        #[cfg(windows)]
        let project_path = r"C:\tmp\project";
        let project = Path::new(project_path);
        let output = project.join("output.txt");
        let directory = ShellDirectory::Reported {
            host: String::new(),
            path: project_path.into(),
        };
        assert_eq!(
            terminal_printed_path("./src/main.rs", &directory),
            Some(project.join("src").join("main.rs"))
        );
        assert_eq!(
            terminal_printed_path(output.to_str().unwrap(), &ShellDirectory::Unreported),
            Some(output.clone())
        );
        assert!(terminal_printed_path("../output.txt", &ShellDirectory::Unreported).is_none());
        let foreign_directory = ShellDirectory::Reported {
            host: "remote.invalid".into(),
            path: project_path.into(),
        };
        assert!(terminal_printed_path("./output.txt", &foreign_directory).is_none());
        assert!(terminal_printed_path(output.to_str().unwrap(), &foreign_directory).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn local_printed_paths_accept_windows_osc7_drive_directories() {
        let mut model = ax_ssh::terminal::TerminalModel::new(80, 24, 10);
        model.process(b"\x1b]7;file://localhost/C:/tmp/project\x07./output.txt");
        let directory = model.directory_at_cell(0, 0);
        assert_eq!(
            terminal_printed_path("./output.txt", directory),
            Some(PathBuf::from(r"C:\tmp\project\output.txt"))
        );
        assert!(terminal_printed_path("/tmp/output.txt", directory).is_none());

        model.process(b"\r\n\x1b]7;file://localhost/tmp/project\x07./output.txt");
        assert!(terminal_printed_path("./output.txt", model.directory_at_cell(1, 0)).is_none());
    }

    #[test]
    fn osc8_local_links_require_a_local_authority_and_absolute_path() {
        #[cfg(unix)]
        let path = "/tmp/report name";
        #[cfg(windows)]
        let path = "/C:/tmp/report name";
        for host in ["", "LOCALHOST", local_hostname().unwrap_or("")] {
            let link = FileHyperlink {
                host: host.into(),
                path: path.into(),
            };
            assert!(terminal_file_path(&link).is_some_and(|path| path.is_absolute()));
        }
        for (host, path) in [("other.invalid", path), ("", "relative")] {
            assert!(
                terminal_file_path(&FileHyperlink {
                    host: host.into(),
                    path: path.into()
                })
                .is_none()
            );
        }
    }

    #[test]
    fn osc8_local_open_accepts_documents_and_directories_but_rejects_launchers() {
        let directory = std::env::temp_dir().join(format!("ax-ssh-osc8-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let file = directory.join("report.md");
        let shortcut = directory.join("shortcut.lnk");
        let package = directory.join("launcher.app");
        fs::write(&file, b"report").unwrap();
        fs::write(&shortcut, b"shortcut").unwrap();
        fs::create_dir(&package).unwrap();
        assert!(terminal_file_for_open(&file).is_ok());
        assert!(terminal_file_for_open(&directory).is_ok());
        assert!(terminal_file_for_open(&shortcut).is_err());
        assert!(terminal_file_for_open(&package).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(terminal_file_for_open(&file).is_err());
        }
        fs::remove_dir_all(&directory).unwrap();
    }

    fn fixture_entry(path: &Path, name: &str) -> LocalDirectoryEntry {
        let metadata = fs::metadata(path).expect("fixture metadata should be readable");
        let file = File::open(path).expect("fixture file should be openable");
        LocalDirectoryEntry {
            name: name.to_owned(),
            path: path.display().to_string(),
            is_dir: false,
            is_symlink: false,
            size: metadata.len(),
            modified: metadata.modified().ok(),
            fingerprint: Some(
                local_file_fingerprint(&file).expect("fixture fingerprint should be readable"),
            ),
        }
    }

    #[test]
    fn local_directory_listing_is_sorted_and_keeps_metadata() {
        let directory =
            std::env::temp_dir().join(format!("ax-ssh-local-files-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).expect("test directory should be created");
        fs::create_dir(directory.join("folder")).expect("test folder should be created");
        fs::write(directory.join("notes.txt"), b"notes").expect("test file should be written");

        let listing = read_local_directory(&directory.display().to_string())
            .expect("test directory should be listed");

        assert_eq!(listing.entries.len(), 2);
        assert_eq!(listing.entries[0].name, "folder");
        assert!(listing.entries[0].is_dir);
        assert_eq!(listing.entries[1].name, "notes.txt");
        assert_eq!(listing.entries[1].size, 5);
        assert!(listing.entries[1].modified.is_some());

        fs::remove_dir_all(&directory).expect("test directory should be removed");
    }

    #[test]
    fn local_directory_text_rejects_control_characters() {
        assert!(!is_safe_display_text("bad\nname"));
        assert!(!is_safe_display_text("bad\u{1b}name"));
        assert!(is_safe_display_text("normal-name"));
    }

    #[test]
    fn local_open_validation_accepts_only_snapshot_regular_files() {
        let directory =
            std::env::temp_dir().join(format!("ax-ssh-local-open-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).expect("test directory should be created");
        let file_path = directory.join("notes.txt");
        fs::write(&file_path, b"notes").expect("test file should be written");
        let entry = fixture_entry(&file_path, "notes.txt");

        let mut validated = validate_local_file_for_open(&directory.display().to_string(), &entry)
            .expect("snapshot regular file should be accepted");
        let mut contents = String::new();
        validated
            .file
            .read_to_string(&mut contents)
            .expect("validated file should remain readable");
        assert_eq!(validated.name, "notes.txt");
        assert_eq!(contents, "notes");

        fs::remove_dir_all(&directory).expect("test directory should be removed");
    }

    #[test]
    fn local_open_validation_rejects_entries_outside_snapshot() {
        let root = std::env::temp_dir().join(format!("ax-ssh-local-open-{}", uuid::Uuid::new_v4()));
        let directory = root.join("listed");
        let outside = root.join("outside.txt");
        fs::create_dir_all(&directory).expect("test directory should be created");
        fs::write(&outside, b"outside").expect("outside file should be written");
        let entry = fixture_entry(&outside, "outside.txt");

        let error = validate_local_file_for_open(&directory.display().to_string(), &entry)
            .expect_err("outside file should be rejected");
        assert!(error.to_string().contains("outside the current directory"));

        fs::remove_dir_all(&root).expect("test directory should be removed");
    }

    #[cfg(unix)]
    #[test]
    fn local_open_validation_rejects_replaced_symlink() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!("ax-ssh-local-open-{}", uuid::Uuid::new_v4()));
        let directory = root.join("listed");
        let target = root.join("target.txt");
        let link = directory.join("notes.txt");
        fs::create_dir_all(&directory).expect("test directory should be created");
        fs::write(&target, b"target").expect("target file should be written");
        symlink(&target, &link).expect("test symlink should be created");
        let entry = fixture_entry(&link, "notes.txt");

        let error = validate_local_file_for_open(&directory.display().to_string(), &entry)
            .expect_err("replacement symlink should be rejected");
        assert!(error.to_string().contains("became a symbolic link"));

        fs::remove_dir_all(&root).expect("test directory should be removed");
    }

    #[test]
    fn local_open_validation_rejects_a_replaced_regular_file() {
        let directory =
            std::env::temp_dir().join(format!("ax-ssh-local-open-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).expect("test directory should be created");
        let file_path = directory.join("notes.txt");
        fs::write(&file_path, b"trusted").expect("test file should be written");
        let entry = fixture_entry(&file_path, "notes.txt");
        fs::remove_file(&file_path).expect("listed fixture should be removed");
        fs::write(&file_path, b"replaced").expect("replacement fixture should be written");

        let error = validate_local_file_for_open(&directory.display().to_string(), &entry)
            .expect_err("replacement with a different file identity should be rejected");
        assert!(error.to_string().contains("changed after it was listed"));

        fs::remove_dir_all(&directory).expect("test directory should be removed");
    }

    #[test]
    fn local_open_validation_rejects_an_in_place_length_change() {
        let directory =
            std::env::temp_dir().join(format!("ax-ssh-local-open-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).expect("test directory should be created");
        let file_path = directory.join("notes.txt");
        fs::write(&file_path, b"trusted").expect("test file should be written");
        let entry = fixture_entry(&file_path, "notes.txt");
        fs::write(&file_path, b"changed-content").expect("fixture should be changed in place");

        let error = validate_local_file_for_open(&directory.display().to_string(), &entry)
            .expect_err("an in-place length change should invalidate the listing fingerprint");
        assert!(error.to_string().contains("changed after it was listed"));

        fs::remove_dir_all(&directory).expect("test directory should be removed");
    }
}
