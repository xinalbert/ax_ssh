//! SFTP discovery operations owned by the transfer worker.

use super::*;
use crate::sftp::SftpDiscoveredDownload;

pub(super) fn validate_download_path(path: &str) -> Result<&str> {
    validate_remote_path(path)?;
    let name = path.rsplit('/').next().unwrap_or_default();
    if name.is_empty() || name == "." || name == ".." {
        anyhow::bail!("remote download path must name a file");
    }
    Ok(name)
}

pub(crate) async fn discover_download_requests<F, Fut>(
    mut opening: F,
    root: SftpDownloadRoot,
    discovered_tx: mpsc::Sender<SftpDiscoveredDownload>,
    cancellation: TransferCancellation,
) -> Result<SftpDiscoverySummary>
where
    F: FnMut() -> Fut + Send,
    Fut: Future<Output = Result<SftpSession>> + Send,
{
    let mut retries = 0_u32;
    let session = loop {
        cancellation.wait_until_running().await?;
        let started = Instant::now();
        let result = async {
            opening()
                .await
                .context("cannot initialize SFTP subsystem for recursive discovery")
        }
        .await;
        match result {
            Ok(session) => {
                tracing::info!(target: "ax_ssh::sftp::transfer::discovery", transfer_id = %root.transfer_id, reused = session.was_reused(), attempt = retries + 1, elapsed_ms = started.elapsed().as_millis(), "SFTP recursive-download initialization completed");
                break session;
            }
            Err(error) => {
                let retry = transfer_error_is_recoverable(&error) && retries < 2;
                warn!(transfer_id = %root.transfer_id, attempt = retries + 1, elapsed_ms = started.elapsed().as_millis(), retry, error = %bounded_error(&error), "SFTP recursive-download initialization failed");
                if !retry {
                    return Err(error);
                }
                retries += 1;
                tokio::time::sleep(Duration::from_secs(u64::from(retries))).await;
            }
        }
    };
    // Never replay discovery after it may have created directories or emitted
    // child requests. Only the initialization above is safe to retry locally.
    let result =
        discover_initialized_download_requests(&session, &root, discovered_tx, &cancellation).await;
    if result
        .as_ref()
        .is_ok_and(|summary| summary.skipped_entries == 0)
    {
        session.recycle();
    }
    result
}

/// Returns whether a single SFTP entry name matches one of the configured
/// transfer-filter patterns. Patterns use `*` as a zero-or-more wildcard.
pub fn transfer_name_matches_filter(name: &str, patterns: &[String]) -> bool {
    patterns
        .iter()
        .any(|pattern| wildcard_matches(pattern, name))
}

pub(super) fn wildcard_matches(pattern: &str, value: &str) -> bool {
    let pattern = pattern.as_bytes();
    let value = value.as_bytes();
    let mut pattern_index = 0;
    let mut value_index = 0;
    let mut star_index = None;
    let mut star_value_index = 0;
    while value_index < value.len() {
        if pattern_index < pattern.len()
            && pattern[pattern_index] != b'*'
            && pattern[pattern_index] == value[value_index]
        {
            pattern_index += 1;
            value_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == b'*' {
            star_index = Some(pattern_index);
            pattern_index += 1;
            star_value_index = value_index;
        } else if let Some(star) = star_index {
            pattern_index = star + 1;
            star_value_index += 1;
            value_index = star_value_index;
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == b'*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

pub(super) async fn discover_initialized_download_requests(
    session: &SftpSession,
    root: &SftpDownloadRoot,
    discovered_tx: mpsc::Sender<SftpDiscoveredDownload>,
    cancellation: &TransferCancellation,
) -> Result<SftpDiscoverySummary> {
    if transfer_name_matches_filter(&root.name, root.filter_patterns()) {
        return Ok(SftpDiscoverySummary {
            discovered_files: 0,
            filtered_entries: 1,
            is_directory: root.expected_directory(),
            ..SftpDiscoverySummary::default()
        });
    }
    cancellation.wait_until_running().await?;
    let attrs = timeout(REQUEST_TIMEOUT, session.lstat(root.remote_path.clone()))
        .await
        .context("inspecting recursive-download root timed out")?
        .with_context(|| format!("cannot inspect remote path {:?}", root.remote_path))?;
    let is_directory = validate_download_root_type(&attrs.attrs, root.expected_directory())?;
    if !is_directory {
        let total_bytes = validate_regular_metadata(&attrs.attrs)?.size;
        let mut request = SftpDownloadRequest::for_local_download(
            if root.expected_directory() {
                stable_child_transfer_id(root.transfer_id, root.remote_path.as_str())
            } else {
                root.transfer_id
            },
            root.remote_path.clone(),
            root.local_directory.clone(),
            vec![root.name.clone()],
            total_bytes,
        )?;
        request.conflict_batch = root.conflict_batch;
        if !root.excludes_remote_path(root.remote_path()) {
            cancellation.wait_until_running().await?;
            discovered_tx
                .send(SftpDiscoveredDownload::Request {
                    root_transfer_id: root.transfer_id,
                    request,
                })
                .await
                .context("SFTP download receiver stopped during discovery")?;
        }
        return Ok(SftpDiscoverySummary {
            discovered_files: 1,
            skipped_entries: 0,
            filtered_entries: 0,
            first_issue: None,
            is_directory: root.expected_directory(),
        });
    }
    cancellation.wait_until_running().await?;
    let handle = timeout(REQUEST_TIMEOUT, session.opendir(root.remote_path.clone()))
        .await
        .context("opening remote download directory timed out")?
        .with_context(|| format!("cannot open remote directory {:?}", root.remote_path))?
        .handle;
    // Materialize the promised root only after the remote directory can be
    // opened, so a rejected or vanished target cannot leave a local shell.
    let root_target =
        LocalDownloadTarget::new(root.local_directory.clone(), vec![root.name.clone()])?;
    if let Err(error) =
        prepare_local_directory(root_target, root.allow_existing_local_directories()).await
    {
        close_remote_handle(session, handle).await;
        return Err(error);
    }
    let mut pending = vec![DownloadDirectoryFrame {
        remote_directory: root.remote_path.clone(),
        local_components: vec![root.name.clone()],
        handle,
        entries: std::collections::VecDeque::new(),
    }];
    let mut summary = SftpDiscoverySummary {
        is_directory: true,
        ..SftpDiscoverySummary::default()
    };
    while !pending.is_empty() {
        cancellation.wait_until_running().await?;
        let frame = pending
            .last_mut()
            .context("download directory stack is empty")?;
        if let Some(file) = frame.entries.pop_front() {
            let entry = download_entry(&frame.remote_directory, file);
            let (name, path, is_directory, size) = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    record_discovery_issue(&mut summary, error);
                    continue;
                }
            };
            if transfer_name_matches_filter(&name, root.filter_patterns()) {
                summary.filtered_entries = summary.filtered_entries.saturating_add(1);
                continue;
            }
            let mut child_components = frame.local_components.clone();
            child_components.push(name.clone());
            if is_directory {
                match timeout(REQUEST_TIMEOUT, session.opendir(path.clone())).await {
                    Ok(Ok(response)) => {
                        let local_target = match LocalDownloadTarget::new(
                            root.local_directory.clone(),
                            child_components.clone(),
                        ) {
                            Ok(target) => target,
                            Err(error) => {
                                close_remote_handle(session, response.handle).await;
                                record_discovery_issue(&mut summary, error);
                                continue;
                            }
                        };
                        if let Err(error) = prepare_local_directory(
                            local_target,
                            root.allow_existing_local_directories(),
                        )
                        .await
                        {
                            close_remote_handle(session, response.handle).await;
                            record_discovery_issue(&mut summary, error);
                            continue;
                        }
                        pending.push(DownloadDirectoryFrame {
                            remote_directory: path,
                            local_components: child_components,
                            handle: response.handle,
                            entries: std::collections::VecDeque::new(),
                        });
                    }
                    Ok(Err(error)) => {
                        record_discovery_issue(
                            &mut summary,
                            anyhow::Error::new(error)
                                .context("cannot open nested remote download directory"),
                        );
                    }
                    Err(_) => {
                        record_discovery_issue(
                            &mut summary,
                            "opening nested remote download directory timed out",
                        );
                    }
                }
                continue;
            }
            let mut request = match SftpDownloadRequest::for_local_download(
                stable_child_transfer_id(root.transfer_id, path.as_str()),
                path,
                root.local_directory.clone(),
                child_components,
                size,
            ) {
                Ok(request) => request,
                Err(error) => {
                    record_discovery_issue(&mut summary, error);
                    continue;
                }
            };
            request.conflict_batch = root.conflict_batch;
            if root.excludes_remote_path(request.remote_path()) {
                continue;
            }
            cancellation.wait_until_running().await?;
            discovered_tx
                .send(SftpDiscoveredDownload::Request {
                    root_transfer_id: root.transfer_id,
                    request,
                })
                .await
                .context("SFTP download receiver stopped during discovery")?;
            summary.discovered_files = summary.discovered_files.saturating_add(1);
            continue;
        }

        let handle = frame.handle.clone();
        let response = timeout(REQUEST_TIMEOUT, session.readdir(handle.clone())).await;
        match response {
            Ok(Ok(names)) if !names.files.is_empty() => frame.entries = names.files.into(),
            Ok(Ok(_)) => {
                if let Some(finished) = pending.pop() {
                    close_remote_handle(session, finished.handle).await;
                }
            }
            Ok(Err(russh_sftp::client::error::Error::Status(status)))
                if status.status_code == StatusCode::Eof =>
            {
                if let Some(finished) = pending.pop() {
                    close_remote_handle(session, finished.handle).await;
                }
            }
            Ok(Err(error)) => {
                record_discovery_issue(
                    &mut summary,
                    anyhow::Error::new(error).context("cannot read remote download directory"),
                );
                if let Some(finished) = pending.pop() {
                    close_remote_handle(session, finished.handle).await;
                }
            }
            Err(_) => {
                record_discovery_issue(&mut summary, "reading remote download directory timed out");
                if let Some(finished) = pending.pop() {
                    close_remote_handle(session, finished.handle).await;
                }
            }
        }
    }
    Ok(summary)
}

pub(super) fn validate_download_root_type(
    attrs: &FileAttributes,
    expected_directory: bool,
) -> Result<bool> {
    if attrs.is_symlink() {
        anyhow::bail!("remote symbolic links cannot be downloaded");
    }
    if attrs.is_regular() {
        if expected_directory {
            anyhow::bail!("remote directory was replaced by a regular file");
        }
        return Ok(false);
    }
    if attrs.is_dir() {
        return Ok(true);
    }
    anyhow::bail!("remote path is neither a regular file nor a directory")
}

fn record_discovery_issue(summary: &mut SftpDiscoverySummary, error: impl std::fmt::Display) {
    summary.skipped_entries = summary.skipped_entries.saturating_add(1);
    if summary.first_issue.is_none() {
        let text = error.to_string();
        let mut chars = text.chars();
        let mut issue = chars.by_ref().take(512).collect::<String>();
        if chars.next().is_some() {
            issue.push('…');
        }
        summary.first_issue = Some(issue);
    }
}

struct DownloadDirectoryFrame {
    remote_directory: String,
    local_components: Vec<String>,
    handle: SftpHandle,
    entries: std::collections::VecDeque<File>,
}

pub(super) fn download_entry(parent: &str, file: File) -> Result<(String, String, bool, u64)> {
    let name = file.filename;
    if name == "."
        || name == ".."
        || name.is_empty()
        || name.chars().any(char::is_control)
        || name.contains(['/', '\\'])
    {
        anyhow::bail!("remote directory contains an unsafe entry name: {name:?}");
    }
    let path = join_remote_path(parent, &name);
    validate_remote_path(&path).context("remote download path is invalid")?;
    if file.attrs.is_symlink() {
        anyhow::bail!(
            "remote directory contains a symbolic link that cannot be downloaded: {path}"
        );
    }
    if file.attrs.is_dir() {
        return Ok((name, path, true, 0));
    }
    if !file.attrs.is_regular() {
        anyhow::bail!("remote directory contains an unsupported file type: {path}");
    }
    let size = file.attrs.size.context("remote file size is unavailable")?;
    Ok((name, path, false, size))
}

pub(super) fn join_remote_path(parent: &str, child: &str) -> String {
    if parent == "/" {
        format!("/{child}")
    } else {
        format!("{parent}/{child}")
    }
}
