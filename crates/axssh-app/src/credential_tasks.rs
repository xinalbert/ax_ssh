//! Tokio boundary for synchronous platform credential operations.

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};

use uuid::Uuid;
use zeroize::Zeroizing;

use axssh_config::config::CredentialStorage;
use axssh_config::credentials::{CredentialBackup, CredentialStore};

pub(crate) fn vault_password_for_save(
    storage: CredentialStorage,
    vault_password: &str,
) -> (Zeroizing<String>, bool) {
    if storage == CredentialStorage::EncryptedVault && vault_password.is_empty() {
        let random = rand::random::<[u8; 32]>();
        return (Zeroizing::new(STANDARD_NO_PAD.encode(random)), true);
    }
    (Zeroizing::new(vault_password.to_owned()), false)
}

pub(super) struct PasswordChange<'a> {
    pub storage: CredentialStorage,
    pub password: &'a str,
    pub vault_password: Option<&'a str>,
    pub vault_password_generated: bool,
    pub previous_vault_password_generated: bool,
    pub previous_storage: Option<CredentialStorage>,
}

pub(super) fn write_password(
    store: CredentialStore,
    session_id: Uuid,
    change: PasswordChange<'_>,
) -> Result<CredentialRollback> {
    let PasswordChange {
        storage,
        password,
        vault_password,
        vault_password_generated,
        previous_vault_password_generated,
        previous_storage,
    } = change;
    let vault_password = match storage {
        CredentialStorage::SystemKeyring => "",
        CredentialStorage::EncryptedVault => {
            vault_password.context("vault password is required")?
        }
    };
    let mut backups = vec![(storage, store.backup(storage, session_id)?)];
    if let Some(previous_storage) = previous_storage.filter(|value| *value != storage) {
        backups.push((
            previous_storage,
            store.backup(previous_storage, session_id)?,
        ));
    }
    let vault_unlock_backup = (vault_password_generated || previous_vault_password_generated)
        .then(|| store.backup_vault_unlock_password(session_id))
        .transpose()?;
    let save_result = match storage {
        CredentialStorage::SystemKeyring => store.save_system_password(session_id, password),
        CredentialStorage::EncryptedVault => {
            store.save_vault_password(session_id, password, vault_password)
        }
    };
    if let Err(error) = save_result {
        if let Err(restore_error) = restore_backups(&store, session_id, backups) {
            return Err(error).context(format!(
                "failed to save remembered password and restore the previous credential: {restore_error}"
            ));
        }
        if let Some(backup) = vault_unlock_backup
            && let Err(restore_error) = store.restore_vault_unlock_password(session_id, backup)
        {
            return Err(error).context(format!(
                "failed to save remembered password and restore the previous vault unlock key: {restore_error}"
            ));
        }
        return Err(error).context("failed to save remembered password");
    }
    let unlock_result = if storage == CredentialStorage::EncryptedVault && vault_password_generated
    {
        store.save_vault_unlock_password(session_id, vault_password)
    } else if previous_vault_password_generated {
        store.delete_vault_unlock_password(session_id)
    } else {
        Ok(())
    };
    if let Err(error) = unlock_result {
        restore_backups(&store, session_id, backups)?;
        if let Some(backup) = vault_unlock_backup {
            store.restore_vault_unlock_password(session_id, backup)?;
        }
        return Err(error).context("failed to save encrypted vault unlock key");
    }
    if let Some(previous_storage) = previous_storage.filter(|value| *value != storage)
        && let Err(error) = store.delete_password(previous_storage, session_id)
    {
        restore_backups(&store, session_id, backups)?;
        if let Some(backup) = vault_unlock_backup {
            store.restore_vault_unlock_password(session_id, backup)?;
        }
        return Err(error).context("failed to remove the replaced remembered password");
    }
    Ok(CredentialRollback {
        store,
        session_id,
        backups,
        vault_unlock_backup,
    })
}

pub(super) struct CredentialRollback {
    store: CredentialStore,
    session_id: Uuid,
    backups: Vec<(CredentialStorage, CredentialBackup)>,
    vault_unlock_backup: Option<Option<Zeroizing<String>>>,
}

impl CredentialRollback {
    pub(super) fn restore_blocking(self) -> Result<()> {
        restore_backups(&self.store, self.session_id, self.backups)?;
        if let Some(backup) = self.vault_unlock_backup {
            self.store
                .restore_vault_unlock_password(self.session_id, backup)?;
        }
        Ok(())
    }
}

pub(super) fn remove_password(
    store: CredentialStore,
    session_id: Uuid,
    previous_storage: CredentialStorage,
    vault_password_generated: bool,
) -> Result<CredentialRollback> {
    let backup = store.backup(previous_storage, session_id)?;
    let vault_unlock_backup = vault_password_generated
        .then(|| store.backup_vault_unlock_password(session_id))
        .transpose()?;
    if let Err(error) = store.delete_password(previous_storage, session_id) {
        return Err(error).context("failed to remove remembered password");
    }
    if vault_password_generated && let Err(error) = store.delete_vault_unlock_password(session_id) {
        restore_backups(&store, session_id, vec![(previous_storage, backup)])?;
        if let Some(unlock_backup) = vault_unlock_backup {
            store.restore_vault_unlock_password(session_id, unlock_backup)?;
        }
        return Err(error).context("failed to remove encrypted vault unlock key");
    }
    Ok(CredentialRollback {
        store,
        session_id,
        backups: vec![(previous_storage, backup)],
        vault_unlock_backup,
    })
}

fn restore_backups(
    store: &CredentialStore,
    session_id: Uuid,
    backups: Vec<(CredentialStorage, CredentialBackup)>,
) -> Result<()> {
    for (storage, backup) in backups {
        store.restore_backup(storage, session_id, backup)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_encrypted_vault_password_generates_a_hidden_key() {
        let (generated, was_generated) =
            vault_password_for_save(CredentialStorage::EncryptedVault, "");
        assert!(was_generated);
        assert_eq!(generated.len(), 43);
        assert!(
            generated
                .chars()
                .all(|character| character.is_ascii_alphanumeric()
                    || matches!(character, '+' | '/' | '='))
        );

        let (provided, was_generated) =
            vault_password_for_save(CredentialStorage::EncryptedVault, "vault-password");
        assert!(!was_generated);
        assert_eq!(provided.as_str(), "vault-password");
    }
}
