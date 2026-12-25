use super::*;

#[test]
fn saving_a_new_password_keeps_it_out_of_profiles_and_rolls_back_on_disk_failure() {
    use axssh_config::config::CredentialStorage;
    use axssh_config::credentials::PasswordEntry;
    use std::sync::Mutex;

    struct Entry(Arc<Mutex<Option<String>>>);

    impl PasswordEntry for Entry {
        fn get_password(&self) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn set_password(&self, password: &str) -> Result<()> {
            *self.0.lock().unwrap() = Some(password.to_owned());
            Ok(())
        }

        fn delete_credential(&self) -> Result<()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(directory.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.settings.credential_storage = CredentialStorage::SystemKeyring;
    config.save(&store).unwrap();
    let stored = Arc::new(Mutex::new(None));
    let entries = stored.clone();
    let credentials =
        CredentialStore::with_entry_factory(directory.path().join("vault"), move |_| {
            Ok(Box::new(Entry(entries.clone())))
        });
    let profile = SessionProfile::new("Server", "server.example.test", "alice");
    let save = |password: &str| Operation::SaveServer {
        expected: None,
        profile: Box::new(profile.clone()),
        password: Some(Zeroizing::new(password.to_owned())),
        connect: true,
    };

    let failed_config = ConfigStore::new(config.path().join("sessions.json"));
    assert!(
        save("discard this")
            .execute_with_credentials(&failed_config, || Ok(credentials.clone()))
            .is_err()
    );
    assert!(stored.lock().unwrap().is_none());

    let result = save("protected fixture")
        .execute_with_credentials(&config, || Ok(credentials.clone()))
        .unwrap();
    assert!(matches!(result, Outcome::Updated {connect: Some(id), ..} if id == profile.id));
    assert_eq!(
        credentials
            .load_system_password(profile.id)
            .unwrap()
            .as_deref(),
        Some("protected fixture")
    );
    assert_eq!(
        config.load().unwrap().sessions[0]
            .ssh()
            .unwrap()
            .credential_storage,
        Some(CredentialStorage::SystemKeyring)
    );
    assert!(
        !std::fs::read_to_string(config.path())
            .unwrap()
            .contains("protected fixture")
    );
}

#[test]
fn save_and_connect_hands_off_only_the_persisted_profile_once() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let store = SessionStore::default();
    let mut sidebar = Sidebar::new(&store);
    let mut saved = SavedSessions::new(config.clone());
    let ctx = egui::Context::default();
    let (send, receive) = oneshot::channel();
    saved.pending = Some(Pending {
        result: receive,
        progress: Progress::Dialog,
    });
    let profile = SessionProfile::new("Database", "db.example.test", "alice");
    let save = |profile: SessionProfile, connect| {
        Operation::SaveServer {
            expected: None,
            profile: Box::new(profile),
            password: None,
            connect,
        }
        .execute(&config)
    };

    assert!(saved.poll(&mut sidebar, &mut [], &ctx).is_none());
    assert!(!config.path().exists());
    let result = save(profile.clone(), true);
    assert!(send.send(result).is_ok());
    assert_eq!(
        config.load().unwrap().sessions,
        std::slice::from_ref(&profile)
    );
    assert_eq!(
        saved.poll(&mut sidebar, &mut [], &ctx).unwrap().connect,
        Some(profile.clone())
    );
    assert_eq!(sidebar.profile(profile.id), Some(&profile));
    assert!(saved.poll(&mut sidebar, &mut [], &ctx).is_none());

    let ordinary = SessionProfile::new("Web", "web.example.test", "bob");
    let (send, receive) = oneshot::channel();
    saved.pending = Some(Pending {
        result: receive,
        progress: Progress::Dialog,
    });
    assert!(send.send(save(ordinary.clone(), false)).is_ok());
    assert!(
        saved
            .poll(&mut sidebar, &mut [], &ctx)
            .unwrap()
            .connect
            .is_none()
    );
    assert_eq!(sidebar.profile(ordinary.id), Some(&ordinary));

    let failed = SessionProfile::new("Other", "other.example.test", "eve");
    let blocked_config = ConfigStore::new(config.path().join("sessions.json"));
    let result = Operation::SaveServer {
        expected: None,
        profile: Box::new(failed.clone()),
        password: None,
        connect: true,
    }
    .execute(&blocked_config);
    let error = result.err().unwrap();
    assert_eq!(error.to_string(), "could not save sessions");
    let (send, receive) = oneshot::channel();
    saved.pending = Some(Pending {
        result: receive,
        progress: Progress::Dialog,
    });
    assert!(send.send(Err(error)).is_ok());
    assert!(saved.poll(&mut sidebar, &mut [], &ctx).is_none());
    assert!(saved.error.is_some());
    assert!(sidebar.profile(failed.id).is_none());
    assert_eq!(config.load().unwrap().sessions.len(), 2);
}

#[test]
fn session_actions_persist_only_the_requested_change() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.add_group("Production").unwrap();
    let mut profile = SessionProfile::new("Database", "db.example.com", "alice");
    profile.group_name = "Production".into();
    store.upsert(profile.clone());
    config.save(&store).unwrap();

    let Outcome::Clipboard(json) = Operation::CopyGroup("Production".into())
        .execute(&config)
        .unwrap()
    else {
        panic!("copy must return clipboard text");
    };
    assert!(json.contains("axssh-session-export"));
    assert!(!json.contains(&profile.id.to_string()));
    assert_eq!(config.load().unwrap().sessions, vec![profile.clone()]);

    Operation::DuplicateGroup("Production".into())
        .execute(&config)
        .unwrap();
    Operation::SaveGroup {
        previous: Some("Production".into()),
        name: "Primary".into(),
    }
    .execute(&config)
    .unwrap();
    Operation::RemoveGroup("Primary".into())
        .execute(&config)
        .unwrap();
    let updated = config.load().unwrap();
    let original = find_profile(&updated, profile.id).unwrap();
    assert!(original.group_name.is_empty());
    assert_eq!(updated.groups, ["Production Copy"]);
    assert_eq!(updated.sessions.len(), 2);
    for preserve_credentials in [false, true] {
        assert!(
            Operation::RemoveServer {
                expected: Box::new(profile.clone()),
                preserve_credentials,
            }
            .execute(&config)
            .is_err()
        );
    }
    Operation::RemoveServer {
        expected: Box::new(original.clone()),
        preserve_credentials: false,
    }
    .execute(&config)
    .unwrap();
    assert_eq!(config.load().unwrap().sessions.len(), 1);
}

#[test]
fn server_deletion_recovers_when_the_protected_vault_key_is_unavailable() {
    use axssh_config::config::CredentialStorage;
    use axssh_config::credentials::PasswordEntry;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct UnlockEntry {
        accessible: Arc<AtomicBool>,
        present: Arc<AtomicBool>,
    }

    impl PasswordEntry for UnlockEntry {
        fn get_password(&self) -> Result<Option<String>> {
            ensure!(
                self.accessible.load(Ordering::Relaxed),
                "fixture access denied"
            );
            Ok(self
                .present
                .load(Ordering::Relaxed)
                .then(|| "test unlock key".into()))
        }

        fn set_password(&self, _: &str) -> Result<()> {
            self.present.store(true, Ordering::Relaxed);
            Ok(())
        }

        fn delete_credential(&self) -> Result<()> {
            assert!(self.accessible.load(Ordering::Relaxed));
            self.present.store(false, Ordering::Relaxed);
            Ok(())
        }
    }

    for preserve_credentials in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(directory.path().join("sessions.json"));
        let vault = directory.path().join("vault");
        let accessible = Arc::new(AtomicBool::new(false));
        let present = Arc::new(AtomicBool::new(true));
        let credentials = CredentialStore::with_entry_factory(&vault, {
            let accessible = accessible.clone();
            let present = present.clone();
            move |account| {
                assert!(account.starts_with("vault-unlock:"));
                Ok(Box::new(UnlockEntry {
                    accessible: accessible.clone(),
                    present: present.clone(),
                }))
            }
        });
        let mut profile = SessionProfile::new("Server", "server.example.test", "alice");
        let ssh = profile.ssh_mut().unwrap();
        ssh.credential_storage = Some(CredentialStorage::EncryptedVault);
        ssh.credential_vault_key_saved = true;
        credentials
            .save_vault_password(profile.id, "test unlock key", "test SSH password")
            .unwrap();
        let record = vault.join(format!("{}.json", profile.id));
        let mut store = SessionStore::default();
        store.upsert(profile.clone());
        config.save(&store).unwrap();

        let mut sessions = SavedSessions::new(config.clone());
        let mut sidebar = Sidebar::new(&store);
        let ctx = egui::Context::default();
        let dialog = Dialog::DeleteServer {
            profile: Box::new(profile.clone()),
            credential_cleanup_failed: false,
        };
        let result = dialog
            .operation()
            .execute_with_credentials(&config, || Ok(credentials.clone()));
        assert!(matches!(result, Ok(Outcome::DeleteCredentialCleanupFailed)));
        let (send, receive) = oneshot::channel();
        sessions.dialog = Some(dialog);
        sessions.pending = Some(Pending {
            result: receive,
            progress: Progress::Dialog,
        });
        assert!(send.send(result).is_ok());
        assert!(sessions.poll(&mut sidebar, &mut [], &ctx).is_none());
        assert!(matches!(
            sessions.dialog,
            Some(Dialog::DeleteServer {
                credential_cleanup_failed: true,
                ..
            })
        ));
        assert_eq!(sidebar.profile(profile.id), Some(&profile));
        assert_eq!(config.load().unwrap().sessions, [profile.clone()]);
        assert!(record.exists());
        assert!(present.load(Ordering::Relaxed));

        accessible.store(!preserve_credentials, Ordering::Relaxed);
        let result = Operation::RemoveServer {
            expected: Box::new(profile.clone()),
            preserve_credentials,
        }
        .execute_with_credentials(&config, || {
            assert!(
                !preserve_credentials,
                "profile-only deletion opened the credential store"
            );
            Ok(credentials)
        });
        let (send, receive) = oneshot::channel();
        sessions.pending = Some(Pending {
            result: receive,
            progress: Progress::Dialog,
        });
        assert!(send.send(result).is_ok());
        assert!(sessions.poll(&mut sidebar, &mut [], &ctx).is_some());
        assert!(!sessions.dialog_open());
        assert!(sidebar.profile(profile.id).is_none());
        assert!(config.load().unwrap().sessions.is_empty());
        assert_eq!(record.exists(), preserve_credentials);
        assert_eq!(present.load(Ordering::Relaxed), preserve_credentials);
    }
}

#[tokio::test]
async fn importing_copied_server_consumes_only_the_requested_paste() {
    use std::time::Duration;

    use axssh_config::config::CredentialStorage;

    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.add_group("Production").unwrap();
    let mut original = SessionProfile::new("Database", "db.example.com", "alice");
    original.group_name = "Production".into();
    let ssh = original.ssh_mut().unwrap();
    ssh.host_key_fingerprint = Some("example-fingerprint".into());
    ssh.credential_storage = Some(CredentialStorage::EncryptedVault);
    ssh.credential_vault_key_saved = true;
    ssh.forward_agent = true;
    store.upsert(original.clone());
    config.save(&store).unwrap();

    let ctx = egui::Context::default();
    let runtime = Handle::current();
    let access = Arc::new(Semaphore::new(1));
    let mut saved = SavedSessions::new(config.clone());
    let mut sidebar = Sidebar::new(&store);
    saved.activate(
        Management::CopyServer(original.id),
        &sidebar,
        &ctx,
        &runtime,
        &access,
    );
    let exported = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(saved.poll(&mut sidebar, &mut [], ui.ctx()).is_none());
            });
            output.textures_delta.clear();
            for command in output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    return text;
                }
            }
            assert!(
                saved.pending.is_some(),
                "copy worker did not publish clipboard text"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let payload: crate::session_transfer::SessionTransferEnvelope =
        serde_json::from_str(&exported).unwrap();
    let exported_ssh = payload.profiles[0].ssh().unwrap();
    assert!(exported_ssh.host_key_fingerprint.is_none());
    assert!(exported_ssh.credential_storage.is_none());
    assert!(!exported_ssh.credential_vault_key_saved);
    assert!(!exported_ssh.forward_agent);

    let ordinary_paste = egui::Event::Paste("ordinary terminal paste".into());
    let mut input = egui::RawInput {
        events: vec![egui::Event::Paste(exported), ordinary_paste.clone()],
        ..Default::default()
    };

    saved.request_import(&ctx);
    saved.receive_import_paste(&mut input, &ctx, &runtime, &access);
    assert!(saved.dialog_open());
    assert_eq!(input.events, std::slice::from_ref(&ordinary_paste));
    saved.receive_import_paste(&mut input, &ctx, &runtime, &access);
    assert_eq!(input.events, [ordinary_paste]);
    let Outcome::Updated {
        sidebar,
        connect: None,
    } = saved.pending.take().unwrap().result.await.unwrap().unwrap()
    else {
        panic!("import must update the saved server list");
    };
    let updated = config.load().unwrap();
    assert_eq!(find_profile(&updated, original.id), Some(&original));
    assert_eq!(updated.sessions.len(), 2);
    let imported = updated
        .sessions
        .iter()
        .find(|profile| profile.id != original.id)
        .unwrap();
    assert_eq!(sidebar.profile(imported.id), Some(imported));
    assert_eq!(imported.name, "Database Copy");
    assert_eq!(imported.group_name, "Production");
    let ssh = imported.ssh().unwrap();
    assert!(ssh.host_key_fingerprint.is_none());
    assert!(!ssh.forward_agent);
}

#[test]
fn importing_copied_group_renames_conflicts_and_leaves_invalid_imports_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.add_group("Production").unwrap();
    config.save(&store).unwrap();
    let Outcome::Clipboard(text) = Operation::CopyGroup("Production".into())
        .execute(&config)
        .unwrap()
    else {
        panic!("copy must return clipboard text");
    };
    assert!(matches!(
        Operation::ImportClipboard(text).execute(&config).unwrap(),
        Outcome::Updated { connect: None, .. }
    ));
    assert!(matches!(
        Operation::ImportClipboard("other clipboard data".into())
            .execute(&config)
            .unwrap(),
        Outcome::InvalidImport
    ));
    let updated = config.load().unwrap();
    assert_eq!(updated.groups, ["Production", "Production Copy"]);
    assert!(updated.sessions.is_empty());
}

#[test]
fn openssh_preview_is_read_only_and_confirm_adds_the_reviewed_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let path = dir.path().join("ssh_config");
    std::fs::write(
        &path,
        "Host database\n HostName db.example.test\n User alice\n Port 2222\n Host proxied\n User alice\n ProxyJump gateway\n Host *\n ForwardAgent yes\n",
    )
    .unwrap();
    let Outcome::OpenSshPreview(preview) = Operation::PreviewOpenSsh(path.clone())
        .execute(&config)
        .unwrap()
    else {
        panic!("expected an OpenSSH preview");
    };
    assert!(!config.path().exists());
    assert_eq!(preview.profiles.len(), 1);
    assert_eq!(preview.profiles[0].name, "database");
    assert!(preview.notes.iter().any(|note| note.contains("proxied")));
    assert!(
        preview
            .notes
            .iter()
            .any(|note| note.contains("forwardagent"))
    );

    // Changes to the file and session store after preview must not change
    // which profiles are imported or overwrite later edits to saved profiles.
    std::fs::write(path, "Host different\n User alice\n").unwrap();
    let mut store = SessionStore::default();
    let existing = SessionProfile::new("database", "old.example.test", "bob");
    store.upsert(existing.clone());
    store.upsert(SessionProfile::new(
        "database Copy",
        "copy.example.test",
        "bob",
    ));
    config.save(&store).unwrap();
    let imported_id = preview.profiles[0].id;
    let preview = Arc::new(preview);
    let Outcome::OpenSshImported { sidebar, count } = Operation::ImportOpenSsh(preview.clone())
        .execute(&config)
        .unwrap()
    else {
        panic!("expected an OpenSSH import result");
    };
    let updated = config.load().unwrap();
    assert_eq!(count, 1);
    assert_eq!(updated.sessions.len(), 3);
    assert_eq!(find_profile(&updated, existing.id), Some(&existing));
    let imported = find_profile(&updated, imported_id).unwrap();
    assert_eq!(sidebar.profile(imported_id), Some(imported));
    assert_eq!(imported.name, "database Copy 2");
    let ssh = imported.ssh().unwrap();
    assert_eq!(ssh.host, "db.example.test");
    assert_eq!(ssh.port, 2222);
    assert!(ssh.host_key_fingerprint.is_none());
    assert!(ssh.credential_storage.is_none());
    assert!(!ssh.forward_agent);

    Operation::ImportOpenSsh(preview).execute(&config).unwrap();
    assert_eq!(config.load().unwrap().sessions, updated.sessions);
}

#[test]
fn openssh_empty_and_unreadable_configurations_leave_sessions_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let path = dir.path().join("ssh_config");
    assert!(
        Operation::PreviewOpenSsh(path.clone())
            .execute(&config)
            .is_err()
    );
    std::fs::write(&path, "Host *\n User alice\n").unwrap();
    let Outcome::OpenSshPreview(preview) =
        Operation::PreviewOpenSsh(path).execute(&config).unwrap()
    else {
        panic!("expected an OpenSSH preview");
    };
    assert!(preview.profiles.is_empty());
    assert!(
        Operation::ImportOpenSsh(Arc::new(preview))
            .execute(&config)
            .is_err()
    );
    assert!(!config.path().exists());
}

#[test]
fn openssh_drop_invalidates_preview_and_escape_leaves_sessions_unsaved() {
    #[derive(Debug)]
    struct FileDrop(PathBuf);

    impl egui::DroppedFile for FileDrop {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            panic!("the drop handler must not read configuration files");
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut saved = SavedSessions::new(config.clone());
    let ctx = egui::Context::default();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let access = Arc::new(Semaphore::new(1));
    let mut sidebar = Sidebar::new(&SessionStore::default());
    let path = dir.path().join("ssh_config");
    std::fs::write(&path, "Host database\n User alice\n").unwrap();
    saved.open_openssh_import(&ctx);
    let result = Operation::PreviewOpenSsh(path).execute(&config);
    let (send, receive) = oneshot::channel();
    assert!(send.send(result).is_ok());
    saved.pending = Some(Pending {
        result: receive,
        progress: Progress::Dialog,
    });
    assert!(saved.poll(&mut sidebar, &mut [], &ctx).is_none());
    let Some(openssh::Dialog::Select(selection)) = &saved.openssh else {
        panic!("expected an OpenSSH dialog");
    };
    assert!(selection.preview.is_some());
    let mut drop = egui::RawInput {
        dropped_files: vec![Arc::new(FileDrop(dir.path().join("other_config")))],
        ..Default::default()
    };
    saved.receive_openssh_drop(&ctx, &mut drop);
    assert!(drop.dropped_files.is_empty());
    let Some(openssh::Dialog::Select(selection)) = &saved.openssh else {
        panic!("expected an OpenSSH dialog");
    };
    assert!(selection.preview.is_none());
    ctx.run_ui(egui::RawInput::default(), |ui| {
        saved.show(ui.ctx(), runtime.handle(), &access);
    })
    .textures_delta
    .clear();
    let escape = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_ui(escape, |ui| {
        saved.show(ui.ctx(), runtime.handle(), &access);
    })
    .textures_delta
    .clear();
    assert!(!saved.dialog_open());
    assert!(!config.path().exists());
}

#[test]
fn forwarding_changes_reject_stale_rules_and_preserve_other_profiles() {
    use crate::egui_preview::forwarding::Change;
    use axssh_config::config::{ForwardingPreset, ForwardingPresetMode};

    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut store = SessionStore::default();
    let profile = SessionProfile::new("Forwarding fixture", "example.test", "user");
    let unrelated = SessionProfile::new("Other fixture", "other.test", "user");
    store.upsert(profile.clone());
    store.upsert(unrelated.clone());
    config.save(&store).unwrap();
    let rule = ForwardingPreset::new(ForwardingPresetMode::Dynamic, "0", "").unwrap();
    let apply = |original, replacement| {
        Operation::SaveForwarding(Change {
            profile: profile.id,
            original,
            replacement,
        })
        .execute(&config)
    };
    apply(None, Some(rule.clone())).unwrap();
    assert!(apply(None, Some(rule.clone())).is_err());
    let mut disabled = rule.clone();
    disabled.enabled = false;
    apply(Some(rule.clone()), Some(disabled.clone())).unwrap();
    assert!(apply(Some(rule), None).is_err());
    let store = config.load().unwrap();
    let saved = find_profile(&store, profile.id).unwrap().ssh().unwrap();
    assert_eq!(saved.forwarding_history, [disabled.clone()]);
    assert_eq!(find_profile(&store, unrelated.id), Some(&unrelated));
    apply(Some(disabled), None).unwrap();
    let store = config.load().unwrap();
    assert!(
        find_profile(&store, profile.id)
            .unwrap()
            .ssh()
            .unwrap()
            .forwarding_history
            .is_empty()
    );
}
