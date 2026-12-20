//! Run platform credential operations outside frontend event loops.

use anyhow::{Context, Result};
use axssh_config::credentials::CredentialStore;
use tokio::time::{Duration, timeout};
use tracing::warn;
use uuid::Uuid;
use zeroize::Zeroizing;

pub(super) const OPERATION_TIMEOUT: Duration = Duration::from_secs(20);

pub(super) async fn load_system_password(session_id: Uuid) -> Result<Option<Zeroizing<String>>> {
    run_read(move || CredentialStore::platform()?.load_system_password(session_id))
        .await
        .map(|password| password.map(Zeroizing::new))
}

pub(super) async fn load_vault_password(
    session_id: Uuid,
    vault_password: Zeroizing<String>,
) -> Result<Option<Zeroizing<String>>> {
    run_read(move || CredentialStore::platform()?.load_vault_password(session_id, &vault_password))
        .await
        .map(|password| password.map(Zeroizing::new))
}

pub(super) async fn load_vault_unlock_password(
    session_id: Uuid,
) -> Result<Option<Zeroizing<String>>> {
    run_read(move || CredentialStore::platform()?.load_or_migrate_vault_unlock_password(session_id))
        .await
        .map(|password| password.map(Zeroizing::new))
}

async fn run_read<T>(operation: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T>
where
    T: Send + 'static,
{
    // A system authorization prompt can outlive the deadline. Keep ownership
    // until it completes so the caller cannot open a second password prompt.
    run_with_deadline(OPERATION_TIMEOUT, "read", operation).await
}

pub(super) async fn run_with_deadline<T>(
    deadline: Duration,
    operation_kind: &'static str,
    operation: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T>
where
    T: Send + 'static,
{
    let mut task = tokio::task::spawn_blocking(operation);
    match timeout(deadline, &mut task).await {
        Ok(result) => result.context("credential task failed")?,
        Err(_) => {
            warn!(
                operation_kind,
                "credential operation exceeded its soft deadline; waiting for the platform operation to finish"
            );
            task.await.context("credential task failed")?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn read_deadline_keeps_waiting_for_authorization_and_preserves_its_result() {
        for denied in [false, true] {
            let (started, start) = tokio::sync::oneshot::channel();
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            let read = tokio::spawn(run_read(move || {
                started.send(()).expect("notify authorization started");
                wait.recv().context("test authorization cancelled")?;
                if denied {
                    anyhow::bail!("test authorization denied");
                }
                Ok(7)
            }));
            start.await.expect("authorization started");
            tokio::time::advance(OPERATION_TIMEOUT + Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
            assert!(
                !read.is_finished(),
                "a native prompt must finish before the caller can offer password entry"
            );
            release.send(()).expect("finish authorization");
            let result = read.await.expect("read task");
            if denied {
                assert_eq!(result.unwrap_err().to_string(), "test authorization denied");
            } else {
                assert_eq!(result.unwrap(), 7);
            }
        }
    }
}
