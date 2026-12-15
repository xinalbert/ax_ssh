use super::*;
use crate::app::terminal_bridge::process_terminal_output;
use crate::app::terminal_presentation::TerminalPresentation;
use ax_ssh::config::{AuthMethod, CredentialStorage};
use std::time::Duration;

fn test_state() -> AppState {
    AppState::new(
        ConfigStore::new(std::env::temp_dir().join(format!("ax-ssh-tabs-{}.json", Uuid::new_v4()))),
        SessionStore::default(),
    )
}

#[test]
fn latency_tab_refresh_coalesces_with_output_and_has_a_bounded_follow_up() {
    let mut state = test_state();
    let tab = Uuid::new_v4();
    assert!(state.request_tab_ui_refresh());
    assert!(!state.request_terminal_ui_refresh(tab, None));
    let batch = state.take_ui_refresh_batch().unwrap();
    assert!(batch.tabs);
    assert!(!batch.full);
    assert_eq!(batch.terminal_ids, HashSet::from([tab]));
    for _ in 0..100 {
        assert!(!state.request_tab_ui_refresh());
    }
    assert!(state.finish_ui_refresh(batch.generation));
    let follow_up = state.take_ui_refresh_batch().unwrap();
    assert!(follow_up.tabs);
    assert!(follow_up.terminal_ids.is_empty());
    assert!(!state.finish_ui_refresh(follow_up.generation));
}

#[test]
fn reconnect_resets_latency_and_non_ssh_tabs_have_no_latency_sample() {
    let mut state = test_state();
    let profile = SessionProfile::new("Remote", "remote.example", "alice");
    let tab = state.open_terminal_tab(&profile);
    let first = Uuid::new_v4();
    let terminal = state.terminal_mut(tab).unwrap();
    assert!(terminal.set_ssh_attempt(Some(first)));
    terminal
        .connection_latency
        .record_sample(Duration::from_millis(800), Instant::now());
    assert!(terminal.set_ssh_attempt(Some(first)));
    assert_eq!(
        terminal.connection_latency.snapshot(Instant::now()).state,
        "poor"
    );
    assert!(terminal.set_ssh_attempt(Some(Uuid::new_v4())));
    assert_eq!(
        terminal.connection_latency.snapshot(Instant::now()).state,
        "measuring"
    );
    let local = state.open_local_shell_tab();
    assert_eq!(
        state
            .tab_summaries()
            .iter()
            .find(|row| row.id == local)
            .unwrap()
            .latency
            .state,
        ""
    );
}

#[test]
fn ui_refresh_gate_includes_requests_that_arrive_before_the_snapshot() {
    let mut state = test_state();
    let tab_id = Uuid::new_v4();

    assert!(state.request_terminal_ui_refresh(tab_id, None));
    assert!(!state.request_full_ui_refresh());
    let batch = state
        .take_ui_refresh_batch()
        .expect("pending refresh batch");
    assert!(batch.full);
    assert!(batch.terminal_ids.is_empty());
    assert_eq!(batch.coalesced_requests, 1);
    assert!(!state.finish_ui_refresh(batch.generation));

    assert!(state.request_terminal_ui_refresh(tab_id, None));
}

#[test]
fn ui_refresh_gate_coalesces_terminal_output_before_snapshot_without_a_follow_up() {
    let mut state = test_state();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();

    assert!(state.request_terminal_ui_refresh(first, None));
    assert!(!state.request_terminal_ui_refresh(second, None));
    let batch = state
        .take_ui_refresh_batch()
        .expect("coalesced refresh batch");
    assert_eq!(batch.terminal_ids, HashSet::from([first, second]));
    assert_eq!(batch.coalesced_requests, 1);
    assert!(!state.finish_ui_refresh(batch.generation));
}

#[test]
fn ui_refresh_gate_follows_up_only_for_requests_after_the_snapshot() {
    let mut state = test_state();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();

    assert!(state.request_terminal_ui_refresh(first, None));
    let batch = state
        .take_ui_refresh_batch()
        .expect("pending refresh batch");
    assert_eq!(batch.terminal_ids, HashSet::from([first]));
    assert!(!state.request_terminal_ui_refresh(second, None));
    assert!(state.finish_ui_refresh(batch.generation));

    let follow_up = state
        .take_ui_refresh_batch()
        .expect("request after snapshot must remain pending");
    assert_eq!(follow_up.terminal_ids, HashSet::from([second]));
    assert_eq!(follow_up.coalesced_requests, 1);
    assert!(!state.finish_ui_refresh(follow_up.generation));
}

#[test]
fn same_profile_opens_independent_terminal_tabs() {
    let mut state = test_state();
    let profile = SessionProfile::new("Local", "localhost", "alice");

    let first = state.open_terminal_tab(&profile);
    let second = state.open_terminal_tab(&profile);

    assert_ne!(first, second);
    assert_eq!(state.tab_summaries().len(), 2);
    assert_eq!(state.tab_summaries()[0].title, "Local #1");
    assert_eq!(state.tab_summaries()[1].title, "Local #2");
    assert_eq!(state.active_tab_id(), Some(second));
}

#[test]
fn keyboard_mouse_focus_and_sync_modes_are_isolated_between_terminal_tabs() {
    let mut state = test_state();
    let profile = SessionProfile::new("Local", "localhost", "alice");
    let first = state.open_terminal_tab(&profile);
    let second = state.open_terminal_tab(&profile);
    state
        .terminal_mut(first)
        .expect("first terminal")
        .terminal
        .as_mut()
        .expect("first model")
        .process(b"\x1b[=31u\x1b[?1000;1004h\x1b[?2026hpartial");

    let first_model = state
        .terminal(first)
        .expect("first terminal")
        .terminal
        .as_ref()
        .expect("first model");
    let second_model = state
        .terminal(second)
        .expect("second terminal")
        .terminal
        .as_ref()
        .expect("second model");
    let key = ax_ssh::terminal::TerminalKey::Text("a".to_owned());
    let key_event = ax_ssh::terminal::TerminalKeyEvent {
        key: Some(&key),
        phase: ax_ssh::terminal::TerminalKeyPhase::Press,
        modifiers: ax_ssh::terminal::TerminalModifiers::default(),
        unshifted: Some('a'),
        shifted: Some('a'),
        base_layout: Some('a'),
        functional_code: None,
        modifier_key: false,
        text: "a",
    };
    assert_eq!(
        first_model.encode_extended_key(&key_event).as_deref(),
        Some(b"\x1b[97;1;97u".as_slice())
    );
    assert_eq!(
        second_model
            .encode_input_key(&key, ax_ssh::terminal::TerminalModifiers::default())
            .as_deref(),
        Some(b"a".as_slice())
    );
    assert!(first_model.focus_reporting_active());
    assert_eq!(
        first_model.encode_focus_event(true),
        Some(b"\x1b[I".to_vec())
    );
    assert!(!second_model.focus_reporting_active());
    assert_eq!(second_model.encode_focus_event(true), None);
    assert!(first_model.mouse_reporting().enabled());
    assert!(!second_model.mouse_reporting().enabled());
    assert!(first_model.synchronized_output_remaining().is_some());
    assert!(second_model.synchronized_output_remaining().is_none());
    assert_eq!(first_model.contents(), "partial");
    assert!(second_model.contents().is_empty());
}

#[test]
fn profile_system_release_uses_latest_available_ssh_tab() {
    let mut state = test_state();
    let profile = SessionProfile::new("Remote", "remote.example", "alice");
    let first = state.open_terminal_tab(&profile);
    let second = state.open_sftp_tab(&profile);
    state.terminal_mut(first).unwrap().system_release = Some("Ubuntu 22.04 LTS".into());
    state.terminal_mut(second).unwrap().system_release = Some("Ubuntu 24.04 LTS".into());
    assert_eq!(
        state.profile_system_releases()[&profile.id],
        "Ubuntu 24.04 LTS"
    );

    state.terminal_mut(second).unwrap().system_release = None;
    assert_eq!(
        state.profile_system_releases()[&profile.id],
        "Ubuntu 22.04 LTS"
    );
    state.terminal_mut(first).unwrap().system_release = None;
    assert!(state.profile_system_releases().is_empty());
}

#[test]
fn active_snapshot_exposes_only_profile_backed_tab_identity() {
    let mut state = test_state();
    let profile = SessionProfile::new("Remote", "remote.example", "alice");

    state.open_terminal_tab(&profile);
    assert_eq!(state.active_snapshot().profile_id, Some(profile.id));

    state.open_local_shell_tab();
    assert_eq!(state.active_snapshot().profile_id, None);

    state.open_settings_tab();
    assert_eq!(state.active_snapshot().profile_id, None);
}

#[test]
fn terminal_notice_shows_retry_for_exhausted_reconnects() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state
        .terminal_mut(tab_id)
        .expect("terminal tab should exist");
    terminal.worker_running = false;
    terminal.status = "Reconnect failed after 5 attempts; retry manually".to_owned();

    let notice = terminal.notice_snapshot();

    assert!(notice.visible);
    assert_eq!(notice.severity, "error");
    assert_eq!(notice.primary_action, "retry");
    assert!(!notice.restart);
    assert_eq!(notice.secondary_action, "close-tab");
}

#[test]
fn terminal_notice_omits_repeated_failure_title() {
    let notice = TerminalNoticeSnapshot::failed(
        "Connection failed: Network is unreachable (os error 51)",
        false,
    );

    assert_eq!(notice.kind, TerminalNoticeKind::Failed);
    assert_eq!(notice.message, "Network is unreachable (os error 51)");
}

#[test]
fn terminal_notice_hides_security_prompt_phases() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state
        .terminal_mut(tab_id)
        .expect("terminal tab should exist");
    terminal.status = "Cannot start password connection: missing password".to_owned();
    assert!(
        terminal.set_ssh_phase(SshConnectionPhase::AwaitingAuthentication {
            vault_unlock_only: false,
        })
    );

    assert!(!terminal.notice_snapshot().visible);
}

#[test]
fn terminal_notice_hides_user_requested_disconnect() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state
        .terminal_mut(tab_id)
        .expect("terminal tab should exist");
    terminal.cancel_reconnect();
    terminal.status = "Disconnected".to_owned();

    assert!(!terminal.notice_snapshot().visible);
}

#[test]
fn osc52_clipboard_read_notice_has_priority_and_pending_is_one_shot() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
    terminal.set_test_pending_clipboard_read(Arc::new(|text| format!("response:{text}")));
    assert_eq!(
        terminal.notice_snapshot().primary_action,
        "allow-osc52-clipboard-read"
    );
    assert!(terminal.clear_pending_clipboard_read());
    assert!(!terminal.notice_snapshot().visible);
}

#[test]
fn osc52_clipboard_read_rejects_stale_token_and_generation() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
    terminal.set_test_pending_clipboard_read(Arc::new(|text| text.to_owned()));
    let (token, generation) = terminal
        .pending_clipboard_read
        .as_ref()
        .map(|pending| (pending.token, pending.generation))
        .expect("pending request should have a key");

    assert!(!terminal.clear_clipboard_read(token.wrapping_add(1), generation));
    assert!(terminal.pending_clipboard_read.is_some());

    terminal.reconnect_generation = generation.wrapping_add(1);
    assert!(!terminal.clear_clipboard_read(token, generation));
    assert!(terminal.pending_clipboard_read.is_some());
}

#[test]
fn osc52_clipboard_read_is_cleared_when_manual_retry_starts() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
    terminal.set_test_pending_clipboard_read(Arc::new(|text| text.to_owned()));

    terminal.prepare_manual_retry();

    assert!(terminal.pending_clipboard_read.is_none());
}

#[test]
fn terminal_notice_allows_local_shell_restart_after_failure() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();
    let terminal = state
        .terminal_mut(tab_id)
        .expect("local terminal tab should exist");
    terminal.worker_running = false;
    terminal.status = "Local shell failed: process exited before startup".to_owned();

    let notice = terminal.notice_snapshot();

    assert!(notice.visible);
    assert_eq!(notice.primary_action, "retry");
    assert!(notice.restart);
    assert_eq!(notice.secondary_action, "close-tab");
}

#[test]
fn terminal_notice_stays_with_its_tab_when_switching_tabs() {
    let mut state = test_state();
    let first = state.open_local_shell_tab();
    let second = state.open_local_shell_tab();
    let first_terminal = state
        .terminal_mut(first)
        .expect("first terminal tab should exist");
    first_terminal.worker_running = false;
    first_terminal.status = "Local shell failed: process exited".to_owned();

    assert!(state.activate_tab(first));
    assert!(state.active_snapshot().notice.visible);

    assert!(state.activate_tab(second));
    assert!(!state.active_snapshot().notice.visible);

    assert!(state.activate_tab(first));
    assert!(state.active_snapshot().notice.restart);
}

#[test]
fn workspace_transfer_keeps_ssh_and_sftp_companion_together() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let terminal_id = state.open_terminal_tab(&profile);
    let sftp_id = state.open_sftp_tab_with_companion(&profile, Some(terminal_id));

    let source_window_id = Uuid::new_v4();
    let transfer = state
        .workspace_transfer_for(terminal_id, source_window_id)
        .expect("terminal should be transferable");

    assert_eq!(transfer.source_window_id, source_window_id);
    assert_eq!(transfer.active_tab_id, Some(terminal_id));
    assert_eq!(transfer.tab_ids, vec![terminal_id, sftp_id]);
    assert_eq!(state.tab_summaries_for(&transfer.tab_ids).len(), 2);
    assert_eq!(state.snapshot_for(Some(sftp_id)).id, Some(sftp_id));
}

#[test]
fn terminal_pane_transfer_keeps_every_terminal_and_its_companion() {
    let mut state = test_state();
    let first_profile = SessionProfile::new("first", "first.example", "alice");
    let second_profile = SessionProfile::new("second", "second.example", "bob");
    let first_terminal = state.open_terminal_tab(&first_profile);
    let second_terminal = state.open_terminal_tab(&second_profile);
    let sftp_id = state.open_sftp_tab_with_companion(&first_profile, Some(first_terminal));

    let transfer = state
        .workspace_transfer_for_terminal_panes(
            &[first_terminal, second_terminal],
            Uuid::new_v4(),
            second_terminal,
        )
        .expect("terminal panes should be transferable");

    assert_eq!(transfer.active_tab_id, Some(second_terminal));
    assert!(transfer.tab_ids.contains(&first_terminal));
    assert!(transfer.tab_ids.contains(&second_terminal));
    assert!(transfer.tab_ids.contains(&sftp_id));
    assert_eq!(transfer.tab_ids.len(), 3);
}

#[test]
fn standalone_sftp_tab_can_transfer_without_becoming_a_terminal_pane() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let sftp_id = state.open_sftp_tab(&profile);

    let transfer = state
        .workspace_transfer_for_sftp(sftp_id, Uuid::new_v4())
        .expect("standalone SFTP tab should be transferable");

    assert_eq!(transfer.tab_ids, vec![sftp_id]);
    assert_eq!(transfer.active_tab_id, Some(sftp_id));
}

#[test]
fn new_ssh_terminal_does_not_inherit_a_one_time_password() {
    let mut state = test_state();
    let profile = SessionProfile::new("remote", "remote.example", "alice");
    let source = state.open_terminal_tab(&profile);
    assert!(
        state
            .terminal_mut(source)
            .expect("source terminal should exist")
            .set_pending_auth_secret(zeroize::Zeroizing::new("temporary-password".to_owned()))
    );

    let child = state.open_terminal_tab(&profile);

    assert!(
        state
            .terminal_mut(child)
            .expect("child terminal should exist")
            .take_pending_auth_secret()
            .is_none()
    );
    assert_eq!(
        state
            .terminal_mut(source)
            .expect("source terminal should remain")
            .take_pending_auth_secret()
            .expect("source one-time password should remain scoped to its tab")
            .as_str(),
        "temporary-password"
    );
}

#[test]
fn non_terminal_tabs_cannot_be_detached() {
    let mut state = test_state();
    let settings_id = state.open_settings_tab();

    assert!(
        state
            .workspace_transfer_for(settings_id, Uuid::new_v4())
            .is_none()
    );
}

#[test]
fn each_ssh_tab_keeps_its_own_authentication_prompt() {
    let mut state = test_state();
    let mut first_profile = SessionProfile::new("first", "first.example", "alice");
    first_profile
        .ssh_mut()
        .expect("profile should be SSH")
        .host_key_fingerprint = Some("SHA256:first".into());
    let mut second_profile = SessionProfile::new("second", "second.example", "bob");
    second_profile
        .ssh_mut()
        .expect("profile should be SSH")
        .host_key_fingerprint = Some("SHA256:second".into());
    state.sessions.upsert(first_profile.clone());
    state.sessions.upsert(second_profile.clone());

    let first_tab = state.open_terminal_tab(&first_profile);
    let second_tab = state.open_terminal_tab(&second_profile);
    state
        .terminal_mut(first_tab)
        .expect("first terminal should exist")
        .set_ssh_phase(SshConnectionPhase::AwaitingAuthentication {
            vault_unlock_only: false,
        });
    state
        .terminal_mut(second_tab)
        .expect("second terminal should exist")
        .set_ssh_phase(SshConnectionPhase::AwaitingAuthentication {
            vault_unlock_only: true,
        });

    assert!(state.activate_tab(first_tab));
    match state.active_security_prompt() {
        ActiveSecurityPrompt::Authentication {
            tab_id,
            profile,
            vault_unlock_only,
            ..
        } => {
            assert_eq!(tab_id, first_tab);
            assert_eq!(profile.id, first_profile.id);
            assert!(!vault_unlock_only);
        }
        ActiveSecurityPrompt::None | ActiveSecurityPrompt::HostKey(_) => {
            panic!("first tab should render its authentication prompt")
        }
    }

    assert!(state.activate_tab(second_tab));
    match state.active_security_prompt() {
        ActiveSecurityPrompt::Authentication {
            tab_id,
            profile,
            vault_unlock_only,
            ..
        } => {
            assert_eq!(tab_id, second_tab);
            assert_eq!(profile.id, second_profile.id);
            assert!(vault_unlock_only);
        }
        ActiveSecurityPrompt::None | ActiveSecurityPrompt::HostKey(_) => {
            panic!("second tab should render its authentication prompt")
        }
    }
}

#[test]
fn one_time_password_is_tab_scoped_and_cleared_on_idle() {
    let mut state = test_state();
    let profile = SessionProfile::new("temporary", "temporary.example", "alice");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");

    assert!(
        terminal.set_pending_auth_secret(zeroize::Zeroizing::new("temporary-password".to_owned()))
    );
    assert_eq!(
        terminal
            .take_pending_auth_secret()
            .expect("password should be available once")
            .as_str(),
        "temporary-password"
    );
    assert!(terminal.take_pending_auth_secret().is_none());

    assert!(
        terminal.set_pending_auth_secret(zeroize::Zeroizing::new("host-key-password".to_owned()))
    );
    assert!(
        terminal.set_ssh_phase(SshConnectionPhase::AwaitingHostKey(PendingHostKey {
            tab_id,
            profile_id: profile.id,
            host: "temporary.example".to_owned(),
            port: 22,
            fingerprint: "SHA256:temporary".to_owned(),
            public_key: None,
            changed: false,
            revoked: false,
        }))
    );
    assert_eq!(
        terminal
            .take_pending_auth_secret()
            .expect("host-key confirmation should preserve the one-time password")
            .as_str(),
        "host-key-password"
    );

    assert!(
        terminal.set_pending_auth_secret(zeroize::Zeroizing::new("second-password".to_owned()))
    );
    assert!(terminal.set_ssh_phase(SshConnectionPhase::Idle));
    assert!(terminal.take_pending_auth_secret().is_none());
}

#[test]
fn closing_one_pending_tab_keeps_another_tabs_authentication_prompt() {
    let mut state = test_state();
    let first_profile = SessionProfile::new("first", "first.example", "alice");
    let mut second_profile = SessionProfile::new("second", "second.example", "bob");
    second_profile
        .ssh_mut()
        .expect("profile should be SSH")
        .host_key_fingerprint = Some("SHA256:second".into());
    state.sessions.upsert(first_profile.clone());
    state.sessions.upsert(second_profile.clone());

    let first_tab = state.open_terminal_tab(&first_profile);
    let second_tab = state.open_terminal_tab(&second_profile);
    let (first_cancel, mut first_cancelled) = oneshot::channel();
    state
        .terminal_mut(first_tab)
        .expect("first terminal should exist")
        .set_ssh_phase(SshConnectionPhase::Probing(PendingProbe {
            tab_id: first_tab,
            profile_id: first_profile.id,
            cancel: first_cancel,
        }));
    state
        .terminal_mut(second_tab)
        .expect("second terminal should exist")
        .set_ssh_phase(SshConnectionPhase::AwaitingAuthentication {
            vault_unlock_only: false,
        });

    state.close_tab(first_tab).expect("first tab should close");
    assert!(first_cancelled.try_recv().is_ok());
    assert!(state.activate_tab(second_tab));
    assert!(matches!(
        state.active_security_prompt(),
        ActiveSecurityPrompt::Authentication { tab_id, profile, .. }
            if tab_id == second_tab && profile.id == second_profile.id
    ));
}

#[test]
fn stale_retry_from_a_closed_duplicate_tab_is_ignored() {
    let mut state = test_state();
    let profile = SessionProfile::new("duplicate", "duplicate.example", "alice");
    let first_tab = state.open_terminal_tab(&profile);
    let second_tab = state.open_terminal_tab(&profile);
    let first_attempt = Uuid::new_v4();
    let second_attempt = Uuid::new_v4();
    state
        .terminal_mut(first_tab)
        .expect("first terminal should exist")
        .set_ssh_attempt(Some(first_attempt));
    state
        .terminal_mut(second_tab)
        .expect("second terminal should exist")
        .set_ssh_attempt(Some(second_attempt));
    state.close_tab(first_tab).expect("first tab should close");
    let state = Arc::new(Mutex::new(state));

    assert!(
        !prepare_authentication_retry(&state, first_tab, profile.id, first_attempt,)
            .expect("stale retry should be ignored without error")
    );
    let state = state.lock().expect("state should remain readable");
    assert_eq!(
        state
            .terminal(second_tab)
            .and_then(TerminalTabState::ssh_route),
        Some((profile.id, Some(second_attempt)))
    );
    assert!(matches!(
        state
            .terminal(second_tab)
            .and_then(TerminalTabState::ssh_phase),
        Some(SshConnectionPhase::Idle)
    ));
}

#[test]
fn stale_stored_credential_cleanup_cannot_reopen_a_closed_tab() {
    let mut state = test_state();
    let profile = SessionProfile::new("duplicate", "duplicate.example", "alice");
    let first_tab = state.open_terminal_tab(&profile);
    let second_tab = state.open_terminal_tab(&profile);
    let first_attempt = Uuid::new_v4();
    let second_attempt = Uuid::new_v4();
    state
        .terminal_mut(first_tab)
        .expect("first terminal should exist")
        .set_ssh_attempt(Some(first_attempt));
    state
        .terminal_mut(second_tab)
        .expect("second terminal should exist")
        .set_ssh_attempt(Some(second_attempt));
    let state = Arc::new(Mutex::new(state));

    let cleanup_id = prepare_stored_credential_retry(&state, first_tab, profile.id, first_attempt)
        .expect("current stored credential retry should transition")
        .expect("cleanup lookup ID");
    state
        .lock()
        .expect("state should remain writable")
        .close_tab(first_tab)
        .expect("first tab should close");

    assert!(!finish_stored_credential_retry(
        &state, first_tab, profile.id, cleanup_id,
    ));
    let state = state.lock().expect("state should remain readable");
    assert_eq!(
        state
            .terminal(second_tab)
            .and_then(TerminalTabState::ssh_route),
        Some((profile.id, Some(second_attempt)))
    );
    assert!(matches!(
        state
            .terminal(second_tab)
            .and_then(TerminalTabState::ssh_phase),
        Some(SshConnectionPhase::Idle)
    ));
}

#[test]
fn stale_credential_lookup_cannot_clear_a_closed_tabs_storage_reference() {
    let mut state = test_state();
    let mut profile = SessionProfile::new("duplicate", "duplicate.example", "alice");
    profile
        .ssh_mut()
        .expect("profile should be SSH")
        .credential_storage = Some(CredentialStorage::SystemKeyring);
    state.sessions.upsert(profile.clone());
    let tab_id = state.open_terminal_tab(&profile);
    state
        .terminal_mut(tab_id)
        .expect("terminal should exist")
        .set_ssh_phase(SshConnectionPhase::LoadingStoredCredential(Uuid::new_v4()));
    let state = Arc::new(Mutex::new(state));

    state
        .lock()
        .expect("state should remain writable")
        .close_tab(tab_id)
        .expect("tab should close");

    assert!(
        !set_credential_storage_while_loading(
            &state,
            tab_id,
            profile.id,
            None,
            None,
            Uuid::new_v4()
        )
        .expect("stale credential result should be ignored without error")
    );
    let state = state.lock().expect("state should remain readable");
    assert_eq!(
        state.sessions.sessions[0]
            .ssh()
            .expect("profile should remain SSH")
            .credential_storage,
        Some(CredentialStorage::SystemKeyring)
    );
}

#[test]
fn rejected_password_cleanup_cannot_finish_or_clear_a_replacement_lookup() {
    let mut app = test_state();
    let mut profile = SessionProfile::new("Credential cleanup", "fixture.invalid", "fixture");
    profile.ssh_mut().unwrap().credential_storage = Some(CredentialStorage::SystemKeyring);
    app.sessions.upsert(profile.clone());
    let tab = app.open_terminal_tab(&profile);
    let attempt = Uuid::new_v4();
    app.terminal_mut(tab)
        .unwrap()
        .set_ssh_attempt(Some(attempt));
    let state = Arc::new(Mutex::new(app));
    let old_id = prepare_stored_credential_retry(&state, tab, profile.id, attempt)
        .unwrap()
        .unwrap();
    let new_id = Uuid::new_v4();
    state
        .lock()
        .unwrap()
        .terminal_mut(tab)
        .unwrap()
        .set_ssh_phase(SshConnectionPhase::LoadingStoredCredential(new_id));
    assert!(!finish_stored_credential_retry(
        &state, tab, profile.id, old_id
    ));
    assert!(
        !set_credential_storage_while_loading(
            &state,
            tab,
            profile.id,
            None,
            Some(&profile),
            old_id
        )
        .unwrap()
    );
    let app = state.lock().unwrap();
    assert!(
        matches!(app.terminal(tab).unwrap().ssh_phase(), Some(SshConnectionPhase::LoadingStoredCredential(id)) if *id == new_id)
    );
    assert_eq!(
        app.sessions
            .sessions
            .iter()
            .find(|candidate| candidate.id == profile.id)
            .unwrap(),
        &profile
    );
}

#[test]
fn settings_and_session_editor_tabs_are_singletons() {
    let mut state = test_state();

    let settings = state.open_settings_tab();
    assert!(state.has_settings_tab());
    state.open_local_shell_tab();
    assert_ne!(state.active_tab_id(), Some(settings));
    assert_eq!(settings, state.open_settings_tab());
    assert_eq!(state.active_tab_id(), Some(settings));
    let editor = state.open_session_editor_tab();
    assert_eq!(editor, state.open_session_editor_tab());
    assert!(state.has_session_editor_tab());
    assert_eq!(state.tab_summaries().len(), 3);

    let closed_editor = state.close_tab(editor).expect("editor should close");
    assert_eq!(closed_editor.kind, ClosedTabKind::SessionEditor);
    assert!(!state.has_session_editor_tab());

    let closed_settings = state.close_tab(settings).expect("settings should close");
    assert_eq!(closed_settings.kind, ClosedTabKind::Settings);
    assert!(!state.has_settings_tab());
}

#[test]
fn closing_the_last_sftp_tab_releases_the_shared_icon_cache() {
    let mut state = test_state();
    let profile = SessionProfile::new("SFTP", "sftp.example", "alice");
    let first = state.open_sftp_tab(&profile);
    let second = state.open_sftp_tab(&profile);

    let first_closed = state.close_tab(first).expect("first SFTP tab should close");
    assert_eq!(
        first_closed.kind,
        ClosedTabKind::Terminal {
            release_file_icon_cache: false,
        }
    );

    let second_closed = state
        .close_tab(second)
        .expect("second SFTP tab should close");
    assert_eq!(
        second_closed.kind,
        ClosedTabKind::Terminal {
            release_file_icon_cache: true,
        }
    );
}

#[test]
fn session_editor_can_switch_between_group_defaults_and_existing_profiles() {
    let mut state = test_state();
    let mut profile = SessionProfile::new("Production", "prod.example", "alice");
    profile.group_name = "Critical".into();
    profile
        .ssh_mut()
        .expect("profile should be SSH")
        .credential_storage = Some(CredentialStorage::SystemKeyring);
    state.sessions.upsert(profile.clone());

    let editor_id = state.open_session_editor_for_group(" Staging ");
    let group_editor = state.active_snapshot().editor.expect("editor should exist");
    assert_eq!(group_editor.profile_id, None);
    assert_eq!(group_editor.group_name, "Staging");
    let group_draft_id = group_editor.draft_id;

    assert!(state.open_session_editor_for_profile(profile.id));
    assert_eq!(state.active_tab_id(), Some(editor_id));
    let profile_editor = state.active_snapshot().editor.expect("editor should exist");
    assert_eq!(profile_editor.profile_id, Some(profile.id));
    assert_ne!(profile_editor.draft_id, group_draft_id);
    assert_eq!(profile_editor.name, "Production");
    assert_eq!(profile_editor.group_name, "Critical");
    assert_eq!(
        state.sessions.sessions[0]
            .ssh()
            .expect("profile should remain SSH")
            .credential_storage,
        Some(CredentialStorage::SystemKeyring)
    );
}

#[test]
fn session_editor_maps_ssh_agent_without_a_private_key_path() {
    let mut state = test_state();
    let mut profile = SessionProfile::new("Agent", "agent.example", "alice");
    profile.ssh_mut().expect("profile should be SSH").auth = AuthMethod::SshAgent;
    state.sessions.upsert(profile.clone());

    assert!(state.open_session_editor_for_profile(profile.id));
    let editor = state.active_snapshot().editor.expect("editor should exist");
    assert_eq!(editor.auth_method, "SSH agent");
    assert!(editor.private_key_path.is_empty());
    assert!(editor.credential_storage.is_empty());
}

#[test]
fn closing_active_tab_selects_a_neighbor() {
    let mut state = test_state();
    let profile = SessionProfile::new("Local", "localhost", "alice");
    let first = state.open_terminal_tab(&profile);
    let second = state.open_terminal_tab(&profile);
    let third = state.open_terminal_tab(&profile);

    assert!(state.activate_tab(second));
    state.close_tab(second).expect("second tab should close");

    assert_eq!(state.active_tab_id(), Some(third));

    state.close_tab(third).expect("third tab should close");

    assert_eq!(state.active_tab_id(), Some(first));
}

#[test]
fn cycling_workspace_tabs_wraps_in_both_directions() {
    let mut state = test_state();
    assert_eq!(state.cycle_tab(true), None);

    let first = state.open_local_shell_tab();
    assert_eq!(state.cycle_tab(true), None);
    assert_eq!(state.active_tab_id(), Some(first));

    let second = state.open_local_shell_tab();
    let third = state.open_local_shell_tab();
    assert_eq!(state.cycle_tab(true), Some(first));
    assert_eq!(state.cycle_tab(false), Some(third));

    assert!(state.activate_tab(first));
    assert_eq!(state.cycle_tab(false), Some(third));
    assert_eq!(state.cycle_tab(true), Some(first));
    assert_eq!(state.cycle_tab(true), Some(second));
}

#[test]
fn moving_workspace_tabs_changes_position_without_renumbering_instances() {
    let mut state = test_state();
    let first = state.open_local_shell_tab();
    let second = state.open_local_shell_tab();
    let third = state.open_local_shell_tab();

    assert!(state.move_tab(third, 0));
    let summaries = state.tab_summaries();
    assert_eq!(
        summaries
            .iter()
            .map(|tab| tab.title.as_str())
            .collect::<Vec<_>>(),
        ["Local Shell #3", "Local Shell #1", "Local Shell #2"]
    );
    assert_eq!(state.active_tab_id(), Some(third));

    assert!(state.move_tab(first, 2));
    assert_eq!(
        state
            .tab_summaries()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        vec![third, second, first]
    );
}

#[test]
fn moving_visible_tabs_ignores_hidden_pane_sessions() {
    let mut state = test_state();
    let first = state.open_local_shell_tab();
    let hidden_pane = state.open_local_shell_tab();
    let second = state.open_local_shell_tab();

    assert!(state.move_tab_for(first, 1, &[first, second]));
    assert_eq!(
        state
            .tab_summaries()
            .into_iter()
            .filter(|tab| tab.id != hidden_pane)
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        vec![second, first]
    );
}

#[test]
fn retiring_one_duplicate_profile_attempt_does_not_touch_the_other() {
    let mut state = test_state();
    let profile = SessionProfile::new("Local", "localhost", "alice");
    let first = state.open_terminal_tab(&profile);
    let second = state.open_terminal_tab(&profile);
    let first_attempt = Uuid::new_v4();
    let second_attempt = Uuid::new_v4();
    state
        .terminal_mut(first)
        .expect("first terminal should exist")
        .set_ssh_attempt(Some(first_attempt));
    state
        .terminal_mut(second)
        .expect("second terminal should exist")
        .set_ssh_attempt(Some(second_attempt));
    state
        .terminal_mut(first)
        .expect("first terminal should exist")
        .sftp
        .open = true;
    state
        .terminal_mut(second)
        .expect("second terminal should exist")
        .sftp
        .open = true;
    let state = Arc::new(Mutex::new(state));

    assert!(retire_session_attempt(
        &state,
        first,
        profile.id,
        first_attempt
    ));
    let state = state.lock().expect("state should remain readable");
    assert_eq!(
        state.terminal(first).and_then(TerminalTabState::ssh_route),
        Some((profile.id, None))
    );
    assert_eq!(
        state.terminal(second).and_then(TerminalTabState::ssh_route),
        Some((profile.id, Some(second_attempt)))
    );
    assert!(
        !state
            .terminal(first)
            .expect("first terminal should remain")
            .sftp
            .open
    );
    assert!(
        state
            .terminal(second)
            .expect("second terminal should remain")
            .sftp
            .open
    );
}

#[test]
fn sftp_reconnect_keeps_the_last_remote_directory_and_one_time_target() {
    let mut state = test_state();
    let profile = SessionProfile::new("files", "files.example", "alice");
    let tab_id =
        state.open_sftp_tab_with_companion_at_path(&profile, None, Some("/srv/target".to_owned()));
    let first_attempt = Uuid::new_v4();
    state
        .terminal_mut(tab_id)
        .expect("SFTP tab should exist")
        .set_ssh_attempt(Some(first_attempt));
    let state = Arc::new(Mutex::new(state));

    assert!(retire_session_attempt(
        &state,
        tab_id,
        profile.id,
        first_attempt
    ));
    {
        let state = state.lock().expect("state should remain readable");
        let terminal = state.terminal(tab_id).expect("SFTP tab should remain");
        assert_eq!(terminal.sftp_initial_path.as_deref(), Some("/srv/target"));
    }

    let second_attempt = Uuid::new_v4();
    {
        let mut state = state.lock().expect("state should remain readable");
        let terminal = state.terminal_mut(tab_id).expect("SFTP tab should remain");
        terminal.set_ssh_attempt(Some(second_attempt));
        terminal.sftp.open = true;
        terminal.sftp.path = "/srv/target/deeper".to_owned();
    }
    assert!(retire_session_attempt(
        &state,
        tab_id,
        profile.id,
        second_attempt
    ));
    let state = state.lock().expect("state should remain readable");
    let terminal = state.terminal(tab_id).expect("SFTP tab should remain");
    assert_eq!(
        terminal.sftp_initial_path.as_deref(),
        Some("/srv/target/deeper")
    );
    assert!(terminal.sftp.path.is_empty());
}

#[test]
fn local_shell_tabs_have_unique_ids_and_independent_numbers() {
    let mut state = test_state();

    let first = state.open_local_shell_tab();
    let second = state.open_local_shell_tab();

    assert_ne!(first, second);
    assert_eq!(state.tab_summaries()[0].title, "Local Shell #1");
    assert_eq!(state.tab_summaries()[1].title, "Local Shell #2");
    assert!(
        state
            .terminal(first)
            .is_some_and(TerminalTabState::is_local)
    );
    assert!(
        state
            .terminal(second)
            .is_some_and(TerminalTabState::is_local)
    );
}

#[test]
fn tab_summaries_preserve_local_source_for_main_and_detached_windows() {
    let mut state = test_state();
    let local = state.open_local_shell_tab();
    assert!(state.apply_terminal_title(local, Some("build".to_owned())));
    let profile = SessionProfile::new("Local Shell #1", "remote.example", "alice");
    let remote = state.open_terminal_tab(&profile);

    for summaries in [
        state.tab_summaries(),
        state.tab_summaries_for(&[local, remote]),
    ] {
        assert_eq!(summaries.len(), 2);
        assert!(summaries.iter().any(|tab| tab.id == local && tab.local));
        assert!(summaries.iter().any(|tab| tab.id == remote && !tab.local));
    }
}

#[test]
fn runtime_terminal_titles_are_not_persisted_and_can_be_empty() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();

    assert!(state.apply_terminal_title(tab_id, Some("build".to_owned())));
    assert_eq!(state.tab_summaries()[0].title, "build");
    assert_eq!(state.workspace_snapshot().tabs[0].title, "Local Shell #1");

    assert!(state.apply_terminal_title(tab_id, Some(String::new())));
    assert_eq!(state.tab_summaries()[0].title, "");
    assert_eq!(state.workspace_snapshot().tabs[0].title, "Local Shell #1");

    assert!(state.apply_terminal_title(tab_id, None));
    assert_eq!(state.tab_summaries()[0].title, "Local Shell #1");
}

#[test]
fn resizing_the_active_terminal_updates_its_snapshot_immediately() {
    let mut state = test_state();
    state.open_local_shell_tab();

    state
        .resize_active_terminal(12, 4)
        .expect("active terminal should be resized");
    let snapshot = state.active_snapshot();
    let terminal = snapshot
        .terminal
        .expect("active terminal snapshot should contain the terminal grid");

    assert_eq!(terminal.max_columns, 12);
    assert_eq!(terminal.lines.len(), 4);
}

#[test]
fn switching_terminal_tabs_exposes_each_tab_grid_size() {
    let mut state = test_state();
    let first = state.open_local_shell_tab();
    state
        .resize_active_terminal(12, 4)
        .expect("first terminal should be resized");

    let second = state.open_local_shell_tab();
    state
        .resize_active_terminal(20, 6)
        .expect("second terminal should be resized");

    assert!(state.activate_tab(first));
    let first_snapshot = state
        .active_snapshot()
        .terminal
        .expect("first terminal snapshot should be present");
    assert_eq!(
        (first_snapshot.max_columns, first_snapshot.lines.len()),
        (12, 4)
    );

    assert!(state.activate_tab(second));
    let second_snapshot = state
        .active_snapshot()
        .terminal
        .expect("second terminal snapshot should be present");
    assert_eq!(
        (second_snapshot.max_columns, second_snapshot.lines.len()),
        (20, 6)
    );
}

#[test]
fn resizing_a_terminal_by_id_does_not_resize_another_pane() {
    let mut state = test_state();
    let first = state.open_local_shell_tab();
    let second = state.open_local_shell_tab();

    state
        .resize_terminal(first, 12, 4)
        .expect("first terminal should resize");
    state
        .resize_terminal(second, 20, 6)
        .expect("second terminal should resize");

    let first_snapshot = state
        .snapshot_for(Some(first))
        .terminal
        .expect("first snapshot should contain a terminal");
    let second_snapshot = state
        .snapshot_for(Some(second))
        .terminal
        .expect("second snapshot should contain a terminal");
    assert_eq!(
        (first_snapshot.max_columns, first_snapshot.lines.len()),
        (12, 4)
    );
    assert_eq!(
        (second_snapshot.max_columns, second_snapshot.lines.len()),
        (20, 6)
    );
}

#[test]
fn terminal_resize_invalidates_local_selection_revision() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();
    let before = state.snapshot_for(Some(tab_id)).selection_revision;

    assert!(
        state
            .resize_terminal(tab_id, 12, 4)
            .expect("terminal should resize")
    );

    let after = state.snapshot_for(Some(tab_id)).selection_revision;
    assert_eq!(after, before + 1);

    assert!(
        !state
            .resize_terminal(tab_id, 12, 4)
            .expect("duplicate terminal resize should be ignored")
    );

    assert_eq!(state.snapshot_for(Some(tab_id)).selection_revision, after);
}

#[test]
fn terminal_scroll_invalidates_selection_only_when_the_viewport_changes() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();
    let terminal = state
        .terminal_mut(tab_id)
        .and_then(|terminal| terminal.terminal.as_mut())
        .expect("local terminal should have a model");
    terminal.resize(10, 3);
    for index in 0..32 {
        terminal.process(format!("line-{index}\r\n").as_bytes());
    }
    let before = state.snapshot_for(Some(tab_id)).selection_revision;

    assert!(state.scroll_terminal(tab_id, 1));
    assert_eq!(
        state
            .terminal(tab_id)
            .and_then(|terminal| terminal.terminal.as_ref())
            .map(TerminalModel::viewport_mode),
        Some(ax_ssh::terminal::TerminalViewportMode::Detached)
    );
    let after = state.snapshot_for(Some(tab_id)).selection_revision;
    assert_eq!(after, before + 1);

    assert!(!state.scroll_terminal(tab_id, 0));
    assert_eq!(state.snapshot_for(Some(tab_id)).selection_revision, after);

    assert!(state.scroll_terminal_to_bottom(tab_id));
    assert_eq!(
        state
            .terminal(tab_id)
            .and_then(|terminal| terminal.terminal.as_ref())
            .map(TerminalModel::viewport_mode),
        Some(ax_ssh::terminal::TerminalViewportMode::Follow)
    );
    let bottom = state.snapshot_for(Some(tab_id)).selection_revision;
    assert_eq!(bottom, after + 1);

    assert!(!state.scroll_terminal_to_bottom(tab_id));
    assert_eq!(state.snapshot_for(Some(tab_id)).selection_revision, bottom);
}

#[test]
fn restored_workspace_terminal_keeps_soft_wrap_and_hard_break_boundaries() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();
    let terminal = state
        .terminal_mut(tab_id)
        .and_then(|terminal| terminal.terminal.as_mut())
        .expect("local terminal should have a model");
    terminal.resize(20, 5);
    terminal.process(b"0123456789abcdefghijXYZ\r\nsecond");

    let workspace = state.workspace_snapshot();
    let mut restored = test_state();
    restored.restore_workspace_tabs(&workspace.tabs);
    let restored_terminal = restored
        .terminal_mut(tab_id)
        .and_then(|terminal| terminal.terminal.as_mut())
        .expect("restored local terminal should have a model");
    restored_terminal.resize(10, 5);
    let narrow = restored_terminal.snapshot();
    assert_eq!(narrow.lines[0].runs[0].text, "0123456789");
    assert_eq!(narrow.lines[1].runs[0].text, "abcdefghij");
    assert_eq!(narrow.lines[2].runs[0].text.trim_end(), "XYZ");
    assert_eq!(narrow.lines[3].runs[0].text.trim_end(), "second");
}

#[test]
fn restored_terminal_can_reflow_to_measured_size_before_a_worker_exists() {
    let mut state = test_state();
    let tab_id = state.open_local_shell_tab();
    state
        .terminal_mut(tab_id)
        .unwrap()
        .terminal
        .as_mut()
        .unwrap()
        .process(b"0123456789abcdefghijXYZ\r\nsecond");
    let workspace = state.workspace_snapshot();
    let mut restored = test_state();
    restored.restore_workspace_tabs(&workspace.tabs);
    assert!(!restored.terminal(tab_id).unwrap().connected);
    assert!(restored.terminal(tab_id).unwrap().worker.is_none());
    assert!(
        restored
            .resize_terminal_with_metrics(tab_id, 100, 30, 8.0, 16.0)
            .unwrap()
    );
    let frame = restored
        .terminal_mut(tab_id)
        .unwrap()
        .terminal
        .as_mut()
        .unwrap()
        .snapshot();
    assert_eq!(frame.max_columns, 100);
    assert_eq!(
        frame.lines[0].runs[0].text.trim_end(),
        "0123456789abcdefghijXYZ"
    );
    assert_eq!(frame.lines[1].runs[0].text.trim_end(), "second");
    assert!(!restored.terminal(tab_id).unwrap().connected);
    assert!(restored.terminal(tab_id).unwrap().worker.is_none());
}

#[test]
fn protocol_columns_survive_pane_resize_and_ris_returns_to_latest_layout() {
    let mut state = test_state();
    let id = state.open_local_shell_tab();
    state
        .resize_terminal_with_metrics(id, 96, 24, 9.4, 18.6)
        .unwrap();
    let revision = state.terminal(id).unwrap().selection_revision;
    process_terminal_output(state.terminal_mut(id).unwrap(), b"\x1b[?3hA").unwrap();
    assert!(state.terminal(id).unwrap().selection_revision > revision);
    let revision = state.terminal(id).unwrap().selection_revision;
    process_terminal_output(state.terminal_mut(id).unwrap(), b"\x1b[?3h").unwrap();
    assert!(state.terminal(id).unwrap().selection_revision > revision);
    assert!(
        state
            .resize_terminal_with_metrics(id, 110, 30, 9.25, 18.75)
            .unwrap()
    );
    let model = state.terminal(id).unwrap().terminal.as_ref().unwrap();
    assert_eq!((model.size().columns(), model.size().rows()), (132, 30));
    assert_eq!(model.backend_size().pixel_width(), 1221);
    process_terminal_output(state.terminal_mut(id).unwrap(), b"\x1bc").unwrap();
    let model = state.terminal(id).unwrap().terminal.as_ref().unwrap();
    assert_eq!((model.size().columns(), model.size().rows()), (110, 30));
    assert_eq!(model.fixed_columns(), None);
}

#[test]
fn sftp_snapshots_require_connected_sftp_tabs_and_remain_isolated() {
    let mut state = test_state();
    let first_profile = SessionProfile::new("first", "first.example", "alice");
    let second_profile = SessionProfile::new("second", "second.example", "bob");
    let first = state.open_sftp_tab(&first_profile);
    let second = state.open_sftp_tab(&second_profile);
    let local = state.open_local_shell_tab();

    assert!(state.activate_tab(first));
    assert!(!state.active_snapshot().sftp.available);

    let first_terminal = state
        .terminal_mut(first)
        .expect("first SFTP terminal should exist");
    first_terminal.connected = true;
    let first_sftp = &mut first_terminal.sftp;
    first_sftp.open = true;
    first_sftp.path = "/home/alice".to_owned();
    Arc::make_mut(&mut first_sftp.entries).push(SftpEntry {
        name: "notes.txt".to_owned(),
        path: "/home/alice/notes.txt".to_owned(),
        is_dir: false,
        is_symlink: false,
        size: 42,
        modified: None,
    });

    assert!(state.activate_tab(first));
    let first_snapshot = state.active_snapshot().sftp;
    assert!(first_snapshot.available);
    assert!(first_snapshot.open);
    assert_eq!(first_snapshot.path, "/home/alice");
    assert_eq!(first_snapshot.entries.len(), 1);

    state
        .terminal_mut(second)
        .expect("second SFTP terminal should exist")
        .connected = true;
    assert!(state.activate_tab(second));
    let second_snapshot = state.active_snapshot().sftp;
    assert!(second_snapshot.available);
    assert!(!second_snapshot.open);
    assert!(second_snapshot.entries.is_empty());

    assert!(state.activate_tab(local));
    assert!(!state.active_snapshot().sftp.available);
}

#[test]
fn line_size_changes_invalidate_local_selection_without_resizing_the_page() {
    use crate::app::terminal_bridge::process_terminal_output;

    let mut state = test_state();
    let id = state.open_local_shell_tab();
    let size = state
        .terminal(id)
        .unwrap()
        .terminal
        .as_ref()
        .unwrap()
        .backend_size();
    for sequence in [b"\x1b#6".as_slice(), b"\x1b#3", b"\x1b#4", b"\x1b[?69h"] {
        let revision = state.terminal(id).unwrap().selection_revision;
        process_terminal_output(state.terminal_mut(id).unwrap(), sequence).unwrap();
        assert!(state.terminal(id).unwrap().selection_revision > revision);
        assert_eq!(
            state
                .terminal(id)
                .unwrap()
                .terminal
                .as_ref()
                .unwrap()
                .backend_size(),
            size
        );
    }
    let revision = state.terminal(id).unwrap().selection_revision;
    process_terminal_output(state.terminal_mut(id).unwrap(), b"\x1b#6").unwrap();
    assert_eq!(state.terminal(id).unwrap().selection_revision, revision);
}

#[test]
fn sftp_transfer_state_covers_progress_pause_resume_and_terminal_phases() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();

    sftp.queue_transfer(transfer_id, "report.txt".to_owned(), 100)
        .expect("transfer should be queued");
    assert_eq!(sftp.transfers[0].direction, SftpTransferDirection::Download);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
    assert!(sftp.transfers[0].phase.cancellable());

    sftp.start_transfer(
        transfer_id,
        "/home/alice/report.txt".to_owned(),
        "report.txt".to_owned(),
        100,
    );
    sftp.update_transfer_progress(transfer_id, 150, 100);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Downloading);
    assert_eq!(sftp.transfers[0].downloaded_bytes, 100);
    assert_eq!(sftp.transfers[0].status, "100%");

    assert!(sftp.request_transfer_pause(transfer_id));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Pausing);
    assert!(sftp.pause_transfer(transfer_id));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Paused);
    assert!(sftp.request_transfer_resume(transfer_id));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Resuming);
    assert!(sftp.resume_transfer(transfer_id, 100, 100));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Downloading);

    assert!(sftp.request_transfer_cancel(transfer_id));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Cancelling);
    assert!(!sftp.transfer_is_cancellable(transfer_id));
    assert!(!sftp.request_transfer_cancel(transfer_id));
    sftp.finish_transfer(
        transfer_id,
        SftpTransferPhase::Cancelled,
        "Cancelled".to_owned(),
    );
    assert!(!sftp.request_transfer_cancel(transfer_id));

    let failed_id = Uuid::new_v4();
    sftp.queue_transfer(failed_id, "broken.txt".to_owned(), 0)
        .expect("second transfer should be queued");
    sftp.start_transfer(
        failed_id,
        "/home/alice/broken.txt".to_owned(),
        "broken.txt".to_owned(),
        0,
    );
    sftp.finish_transfer(
        failed_id,
        SftpTransferPhase::Failed,
        "opener failed".to_owned(),
    );
    assert_eq!(sftp.transfers[1].phase, SftpTransferPhase::Failed);
    assert!(!sftp.transfers[1].phase.cancellable());
}

#[test]
fn sftp_recovery_rows_keep_checkpoint_progress_and_replay_intents() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();
    let local_path = std::env::temp_dir().join(format!("axssh-resume-{transfer_id}.bin"));

    sftp.offer_recovered_transfer(ax_ssh::sftp::SftpRecovery {
        transfer_id,
        remote_path: "/srv/report.bin".to_owned(),
        local_path: local_path.clone(),
        total_bytes: 100,
        offset: 40,
        upload: false,
        publication_uncertain: false,
    });

    assert_eq!(sftp.transfers.len(), 1);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Paused);
    assert_eq!(sftp.transfers[0].downloaded_bytes, 40);
    assert_eq!(sftp.transfers[0].status, "Ready to resume");
    assert!(sftp.transfer_intents().iter().any(|intent| matches!(
        intent,
        SftpTransferIntent::DownloadRoot { transfer_id: id, remote_path, .. }
            if *id == transfer_id && remote_path == "/srv/report.bin"
    )));

    sftp.offer_recovered_transfer(ax_ssh::sftp::SftpRecovery {
        transfer_id: Uuid::new_v4(),
        remote_path: "/srv/uncertain.bin".to_owned(),
        local_path,
        total_bytes: 20,
        offset: 10,
        upload: true,
        publication_uncertain: true,
    });
    assert_eq!(sftp.transfers[1].phase, SftpTransferPhase::Failed);
    assert!(sftp.transfer_intents().iter().all(|intent| {
        !matches!(intent, SftpTransferIntent::Upload { remote_path, .. } if remote_path == "/srv/uncertain.bin")
    }));
}

#[test]
fn sftp_transfer_rows_do_not_drop_entries_after_512() {
    let mut sftp = SftpBrowserState::default();
    for index in 0..520 {
        sftp.queue_transfer(Uuid::new_v4(), format!("file-{index}.bin"), 1)
            .expect("all transfer rows should be retained");
    }
    assert_eq!(sftp.transfers.len(), 520);
}

#[test]
fn completed_sftp_download_is_retained_without_opening() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();
    let local_path = std::path::PathBuf::from("/tmp/report.txt");

    sftp.queue_transfer(transfer_id, "report.txt".to_owned(), 100)
        .expect("transfer should be queued");
    sftp.start_transfer(
        transfer_id,
        "/home/alice/report.txt".to_owned(),
        "report.txt".to_owned(),
        100,
    );

    assert!(sftp.finish_downloaded_transfer(transfer_id, 100, local_path.clone()));
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Completed);
    assert_eq!(sftp.transfers[0].status, "Downloaded");
    assert!(!sftp.transfers[0].phase.active());
    assert_eq!(
        sftp.completed_transfer_local_path(transfer_id),
        Some(local_path)
    );
}

#[test]
fn queued_upload_is_not_reclassified_by_worker_queue_event() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();

    sftp.queue_upload_transfer(
        transfer_id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/home/alice/upload.txt".to_owned(),
    )
    .expect("upload should be queued before the worker acknowledges it");

    sftp.queue_transfer(transfer_id, "upload.txt".to_owned(), 10)
        .expect("a worker queue acknowledgement should update the existing row");

    let transfer = &sftp.transfers[0];
    assert_eq!(transfer.direction, SftpTransferDirection::Upload);
    assert!(transfer.pausable);
    assert_eq!(
        transfer.local_path.as_deref(),
        Some(std::path::Path::new("/tmp/upload.txt"))
    );
    assert_eq!(
        transfer.remote_path.as_deref(),
        Some("/home/alice/upload.txt")
    );
}

#[test]
fn sftp_reconnect_preserves_download_upload_and_conflict_intents() {
    let mut sftp = SftpBrowserState::default();
    let download = Uuid::new_v4();
    let upload = Uuid::new_v4();
    let conflict = Uuid::new_v4();
    let batch = Uuid::new_v4();

    sftp.queue_transfer_event(
        download,
        "report.txt".to_owned(),
        100,
        false,
        Some("/tmp/report.txt".into()),
        Some("/remote/report.txt".to_owned()),
    )
    .expect("download should queue");
    sftp.start_transfer(
        download,
        "/remote/report.txt".to_owned(),
        "report.txt".to_owned(),
        100,
    );
    sftp.update_transfer_progress(download, 40, 100);
    sftp.register_download_root_intent(
        download,
        None,
        "/remote/report.txt".to_owned(),
        "/tmp".into(),
        vec![],
        false,
    );

    for (id, name) in [(upload, "upload.txt"), (conflict, "conflict.txt")] {
        sftp.queue_upload_transfer(
            id,
            name.to_owned(),
            10,
            format!("/tmp/{name}").into(),
            format!("/remote/{name}"),
        )
        .expect("upload should queue");
        sftp.register_upload_intent(
            id,
            batch,
            format!("/remote/{name}"),
            format!("/tmp/{name}").into(),
            10,
            vec![],
        );
    }
    sftp.start_transfer(
        upload,
        "/remote/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );
    sftp.start_transfer(
        conflict,
        "/remote/conflict.txt".to_owned(),
        "conflict.txt".to_owned(),
        10,
    );
    sftp.record_transfer_conflict(PendingSftpConflict {
        upload: true,
        transfer_id: conflict,
        batch_id: batch,
        name: "conflict.txt".to_owned(),
        target_size: Some(4),
        target_modified: Some(2),
    });

    sftp.prepare_for_reconnect();

    assert_eq!(sftp.transfer_intents().len(), 3);
    assert!(sftp.transfer_conflicts.is_empty());
    assert!(sftp.transfers.iter().all(|transfer| {
        transfer.phase == SftpTransferPhase::Queued
            && transfer.status == "Waiting for reconnection"
            && transfer.downloaded_bytes == 0
    }));
}

#[test]
fn terminal_transfer_outcome_removes_its_reconnect_intent() {
    let mut sftp = SftpBrowserState::default();
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/remote/upload.txt".to_owned(),
    )
    .expect("upload should queue");
    sftp.register_upload_intent(
        id,
        Uuid::new_v4(),
        "/remote/upload.txt".to_owned(),
        "/tmp/upload.txt".into(),
        10,
        vec![],
    );
    sftp.start_transfer(
        id,
        "/remote/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );
    sftp.finish_transfer(id, SftpTransferPhase::Completed, "Uploaded".to_owned());

    assert!(sftp.transfer_intents().is_empty());
}

#[test]
fn reconnect_restarts_directory_discovery_and_discards_stale_children() {
    let mut sftp = SftpBrowserState::default();
    let root = Uuid::new_v4();
    let child = Uuid::new_v4();
    sftp.begin_download_discovery(
        root,
        "directory".to_owned(),
        "/tmp/directory".into(),
        "/remote/directory".to_owned(),
    )
    .expect("directory should queue");
    sftp.register_download_root_intent(
        root,
        None,
        "/remote/directory".to_owned(),
        "/tmp".into(),
        vec![],
        true,
    );
    sftp.queue_transfer_event(
        child,
        "directory/old.txt".to_owned(),
        10,
        false,
        Some("/tmp/directory/old.txt".into()),
        Some("/remote/directory/old.txt".to_owned()),
    )
    .expect("discovered child should queue");

    sftp.prepare_for_reconnect();

    assert!(sftp.pending_download_roots.contains(&root));
    assert!(sftp.scanning_download_roots.contains(&root));
    assert!(sftp.transfers.iter().any(|transfer| transfer.id == root));
    assert!(!sftp.transfers.iter().any(|transfer| transfer.id == child));
}

#[test]
fn reconnect_preserves_completed_directory_children_as_discovery_exclusions() {
    let mut sftp = SftpBrowserState::default();
    let root = Uuid::new_v4();
    let child = Uuid::new_v4();
    sftp.begin_download_discovery(
        root,
        "directory".to_owned(),
        "/tmp/directory".into(),
        "/remote/directory".to_owned(),
    )
    .expect("directory should queue");
    sftp.register_download_root_intent(
        root,
        None,
        "/remote/directory".to_owned(),
        "/tmp".into(),
        vec![],
        true,
    );
    sftp.queue_transfer_event(
        child,
        "done.txt".to_owned(),
        10,
        false,
        Some("/tmp/directory/done.txt".into()),
        Some("/remote/directory/done.txt".to_owned()),
    )
    .expect("child should queue");
    sftp.register_discovered_download_intent(root, child);
    sftp.start_transfer(
        child,
        "/remote/directory/done.txt".to_owned(),
        "done.txt".to_owned(),
        10,
    );
    assert!(sftp.finish_downloaded_transfer(child, 10, "/tmp/directory/done.txt".into()));

    sftp.prepare_for_reconnect();

    assert_eq!(
        sftp.completed_directory_child_paths(root),
        HashSet::from(["/remote/directory/done.txt".to_owned()])
    );
    assert!(sftp.transfers.iter().any(|transfer| transfer.id == child));
}

#[test]
fn cancelling_a_transfer_removes_its_reconnect_intent_immediately() {
    let mut sftp = SftpBrowserState::default();
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/remote/upload.txt".to_owned(),
    )
    .expect("upload should queue");
    sftp.register_upload_intent(
        id,
        Uuid::new_v4(),
        "/remote/upload.txt".to_owned(),
        "/tmp/upload.txt".into(),
        10,
        vec![],
    );

    assert!(sftp.request_transfer_cancel(id));
    sftp.prepare_for_reconnect();

    assert!(sftp.transfer_intents().is_empty());
    assert!(!sftp.transfers.iter().any(|transfer| transfer.id == id));
}

#[test]
fn reconnect_intent_revision_changes_when_a_transfer_is_registered_or_cancelled() {
    let mut sftp = SftpBrowserState::default();
    let initial = sftp.transfer_intents_with_revision().0;
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/remote/upload.txt".to_owned(),
    )
    .expect("upload should queue");
    sftp.register_upload_intent(
        id,
        Uuid::new_v4(),
        "/remote/upload.txt".to_owned(),
        "/tmp/upload.txt".into(),
        10,
        vec![],
    );
    let registered = sftp.transfer_intents_with_revision().0;
    assert_ne!(registered, initial);

    assert!(sftp.request_transfer_cancel(id));
    assert!(sftp.transfer_intents().is_empty());
    assert_ne!(sftp.transfer_intents_with_revision().0, registered);
}

#[test]
fn transfer_conflicts_resolve_only_the_selected_batch_and_retry_as_uploads() {
    let mut sftp = SftpBrowserState::default();
    let batch = Uuid::new_v4();
    let other_batch = Uuid::new_v4();
    let ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    for (index, id) in ids.iter().copied().enumerate() {
        sftp.queue_upload_transfer(
            id,
            format!("file-{index}.txt"),
            10,
            format!("/tmp/file-{index}.txt").into(),
            format!("/remote/file-{index}.txt"),
        )
        .expect("upload should be queued");
        sftp.start_transfer(
            id,
            format!("/remote/file-{index}.txt"),
            format!("file-{index}.txt"),
            10,
        );
        sftp.record_transfer_conflict(PendingSftpConflict {
            upload: true,
            transfer_id: id,
            batch_id: if index < 2 { batch } else { other_batch },
            name: format!("file-{index}.txt"),
            target_size: Some(5),
            target_modified: Some(42),
        });
    }

    assert_eq!(
        sftp.snapshot(true)
            .transfer_conflict
            .as_ref()
            .map(|item| item.transfer_id),
        Some(ids[0])
    );
    sftp.resolve_transfer_conflict(ids[0], true);
    assert_eq!(
        sftp.snapshot(true)
            .transfer_conflict
            .as_ref()
            .map(|item| item.transfer_id),
        Some(ids[2])
    );
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
    assert_eq!(sftp.transfers[1].phase, SftpTransferPhase::Queued);
    assert_eq!(sftp.transfers[2].phase, SftpTransferPhase::AwaitingConflict);

    sftp.queue_transfer(ids[0], "file-0.txt".to_owned(), 10)
        .expect("worker retry acknowledgement should be accepted");
    sftp.start_transfer(
        ids[0],
        "/remote/file-0.txt".to_owned(),
        "file-0.txt".to_owned(),
        10,
    );
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Uploading);
    sftp.finish_transfer(
        ids[0],
        SftpTransferPhase::Skipped,
        "Skipped existing remote file".to_owned(),
    );
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Skipped);
}

#[test]
fn download_conflict_batches_preserve_direction_pause_and_reconnect_identity() {
    let mut sftp = SftpBrowserState::default();
    let batch = Uuid::new_v4();
    let ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    for (index, id) in ids.into_iter().enumerate() {
        let upload = index == 2;
        sftp.queue_transfer_event(
            id,
            format!("file-{index}.txt"),
            10,
            upload,
            Some(format!("/tmp/file-{index}.txt").into()),
            Some(format!("/remote/file-{index}.txt")),
        )
        .expect("queue");
        if !upload {
            sftp.register_download_root_intent(
                id,
                Some(batch),
                format!("/remote/file-{index}.txt"),
                "/tmp".into(),
                Vec::new(),
                false,
            );
        }
        sftp.record_transfer_conflict(PendingSftpConflict {
            upload,
            transfer_id: id,
            batch_id: batch,
            name: format!("file-{index}.txt"),
            target_size: Some(4),
            target_modified: Some(42),
        });
    }
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::AwaitingConflict);
    sftp.apply_transfer_control(ids[1], true, false);
    sftp.resolve_transfer_conflict(ids[0], true);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
    assert_eq!(sftp.transfers[1].phase, SftpTransferPhase::Paused);
    assert_eq!(
        sftp.transfer_conflicts
            .front()
            .expect("upload remains")
            .transfer_id,
        ids[2]
    );
    sftp.apply_transfer_control(ids[1], false, false);
    assert_eq!(sftp.transfers[1].phase, SftpTransferPhase::Queued);
    sftp.prepare_for_reconnect();
    assert!(sftp.transfer_conflicts.is_empty());
    let intents = sftp.transfer_intents();
    assert!(
        intents.iter().all(|intent| matches!(intent,
        SftpTransferIntent::DownloadRoot { conflict_batch: Some(actual), .. } if *actual == batch))
    );
    assert_eq!(intents.len(), 2);
}

#[test]
fn skipped_downloads_finish_from_active_states_and_are_excluded_on_replay() {
    for paused in [false, true] {
        let mut sftp = SftpBrowserState::default();
        let root = Uuid::new_v4();
        let id = Uuid::new_v4();
        sftp.begin_download_discovery(
            root,
            "root".into(),
            "/tmp/root".into(),
            "/remote/root".into(),
        )
        .expect("root");
        sftp.register_download_root_intent(
            root,
            Some(root),
            "/remote/root".into(),
            "/tmp".into(),
            Vec::new(),
            true,
        );
        sftp.queue_transfer_event(
            id,
            "root/file.txt".into(),
            4,
            false,
            Some("/tmp/root/file.txt".into()),
            Some("/remote/root/file.txt".into()),
        )
        .expect("child");
        sftp.register_discovered_download_intent(root, id);
        sftp.start_transfer(
            id,
            "/remote/root/file.txt".into(),
            "root/file.txt".into(),
            4,
        );
        if paused {
            sftp.apply_transfer_control(id, true, false);
        }
        sftp.finish_transfer(id, SftpTransferPhase::Skipped, "Skipped".into());
        assert_eq!(
            sftp.transfers
                .iter()
                .find(|row| row.id == id)
                .expect("child")
                .phase,
            SftpTransferPhase::Skipped
        );
        assert!(
            sftp.completed_directory_child_paths(root)
                .contains("/remote/root/file.txt")
        );
        sftp.finish_download_root(root, 1, 0, 0, 1, 0, false, None);
        assert_eq!(
            sftp.transfers
                .iter()
                .find(|row| row.id == root)
                .expect("root")
                .phase,
            SftpTransferPhase::Skipped
        );
        assert!(sftp.transfer_intents().is_empty());
    }
}

#[test]
fn filtered_download_entries_do_not_mark_successful_directories_failed() {
    for (files, errors, filtered, failed, expected) in [
        (2, 0, 3, 0, SftpTransferPhase::Completed),
        (0, 0, 3, 0, SftpTransferPhase::Skipped),
        (2, 1, 3, 0, SftpTransferPhase::Failed),
        (2, 0, 3, 1, SftpTransferPhase::Failed),
    ] {
        let mut sftp = SftpBrowserState::default();
        let root = Uuid::new_v4();
        sftp.begin_download_discovery(
            root,
            "root".into(),
            "/tmp/root".into(),
            "/remote/root".into(),
        )
        .expect("directory root");
        sftp.finish_download_root(root, files, errors, filtered, 0, failed, false, None);
        let row = sftp
            .transfers
            .iter()
            .find(|row| row.id == root)
            .expect("root row");
        assert_eq!(row.phase, expected);
        assert!(row.status.contains("skipped"));
    }
}

#[test]
fn upload_retry_acknowledgement_clears_a_late_conflict_event() {
    let mut sftp = SftpBrowserState::default();
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "report.txt".to_owned(),
        10,
        "/tmp/report.txt".into(),
        "/remote/report.txt".to_owned(),
    )
    .expect("upload should be queued");
    sftp.start_transfer(
        id,
        "/remote/report.txt".to_owned(),
        "report.txt".to_owned(),
        10,
    );
    sftp.record_transfer_conflict(PendingSftpConflict {
        upload: true,
        transfer_id: id,
        batch_id: Uuid::new_v4(),
        name: "report.txt".to_owned(),
        target_size: Some(5),
        target_modified: Some(42),
    });

    sftp.queue_transfer(id, "report.txt".to_owned(), 10)
        .expect("worker retry acknowledgement should be accepted");

    assert!(sftp.transfer_conflicts.is_empty());
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
}

#[test]
fn sftp_upload_transfer_exposes_pause_and_resume_controls() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();

    sftp.queue_upload_transfer(
        transfer_id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/home/alice/upload.txt".to_owned(),
    )
    .expect("upload should be queued");
    assert_eq!(sftp.transfers[0].direction, SftpTransferDirection::Upload);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
    sftp.start_transfer(
        transfer_id,
        "/home/alice/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );

    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Uploading);
    assert!(sftp.transfer_is_pausable(transfer_id));
    assert!(sftp.request_transfer_pause(transfer_id));
    let snapshot = sftp.snapshot(true);
    assert!(snapshot.transfers[0].pausable);
    assert_eq!(
        snapshot.transfers[0].direction,
        SftpTransferDirection::Upload
    );
    assert_eq!(snapshot.transfer_selected_pausable_count, 0);

    assert!(sftp.transfer_is_cancellable(transfer_id));
    assert!(sftp.request_transfer_cancel(transfer_id));
    sftp.finish_transfer(
        transfer_id,
        SftpTransferPhase::Failed,
        "upload failed".to_owned(),
    );
    assert_eq!(sftp.transfers[0].direction, SftpTransferDirection::Upload);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Failed);
}

#[test]
fn empty_sftp_upload_keeps_upload_status() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();

    sftp.queue_upload_transfer(
        transfer_id,
        "empty.txt".to_owned(),
        0,
        "/tmp/empty.txt".into(),
        "/home/alice/empty.txt".to_owned(),
    )
    .expect("empty upload should be queued");
    sftp.start_transfer(
        transfer_id,
        "/home/alice/empty.txt".to_owned(),
        "empty.txt".to_owned(),
        0,
    );
    sftp.update_transfer_progress(transfer_id, 0, 0);

    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Uploading);
    assert_eq!(sftp.transfers[0].status, "Uploading");
}

#[test]
fn completed_upload_refreshes_only_its_visible_remote_directory() {
    let mut sftp = SftpBrowserState {
        open: true,
        path: "/home/alice".to_owned(),
        ..SftpBrowserState::default()
    };
    let transfer_id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        transfer_id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/home/alice/upload.txt".to_owned(),
    )
    .expect("upload should be queued");
    sftp.start_transfer(
        transfer_id,
        "/home/alice/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );

    assert_eq!(
        sftp.finish_uploaded_transfer(transfer_id),
        Some("/home/alice".to_owned())
    );
    assert_eq!(
        sftp.begin_refresh_after_remote_change("/home/alice")
            .expect("refresh intent should be valid"),
        Some((1, "/home/alice".to_owned()))
    );
    assert!(sftp.loading);
    assert_eq!(
        sftp.completed_transfer_local_path(transfer_id),
        Some("/tmp/upload.txt".into())
    );
    assert!(sftp.remove_finished_transfer(transfer_id));
    assert!(sftp.transfers.is_empty());
}

#[test]
fn sftp_refresh_coalesces_remote_changes_and_discards_stale_directory() {
    let mut sftp = SftpBrowserState {
        open: true,
        path: "/home/alice".to_owned(),
        ..SftpBrowserState::default()
    };
    assert_eq!(
        sftp.visible_remote_directory_for_file("/home/alice/nested/file.txt"),
        Some("/home/alice".to_owned())
    );
    assert_eq!(
        sftp.visible_remote_directory_for_file("/home/alice-other/file.txt"),
        None
    );

    let first = sftp
        .begin_refresh_after_remote_change("/home/alice")
        .expect("first refresh should be accepted")
        .expect("first refresh should start");
    assert_eq!(first.1, "/home/alice");
    assert_eq!(
        sftp.begin_refresh_after_remote_change("/home/alice")
            .expect("second change should be queued"),
        None
    );
    sftp.complete_navigation("/home/alice".to_owned());
    let follow_up = sftp
        .begin_pending_auto_refresh()
        .expect("pending refresh should be accepted")
        .expect("pending refresh should start");
    assert!(follow_up.0 > first.0);
    sftp.complete_navigation("/home/alice".to_owned());
    assert_eq!(sftp.begin_pending_auto_refresh().unwrap(), None);

    sftp.begin_navigation(SftpNavigation::Direct, Some("/home/other".to_owned()))
        .expect("navigation should start");
    assert_eq!(
        sftp.begin_refresh_after_remote_change("/home/alice")
            .expect("change during navigation should be queued"),
        None
    );
    sftp.complete_navigation("/home/other".to_owned());
    assert_eq!(sftp.begin_pending_auto_refresh().unwrap(), None);
}

#[test]
fn nested_upload_refreshes_visible_ancestor() {
    let mut sftp = SftpBrowserState {
        open: true,
        path: "/home/alice".to_owned(),
        ..SftpBrowserState::default()
    };
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "nested.txt".to_owned(),
        5,
        "/tmp/nested.txt".into(),
        "/home/alice/folder/nested.txt".to_owned(),
    )
    .expect("nested upload should queue");
    sftp.start_transfer(
        id,
        "/home/alice/folder/nested.txt".to_owned(),
        "nested.txt".to_owned(),
        5,
    );
    assert_eq!(
        sftp.finish_uploaded_transfer(id),
        Some("/home/alice".to_owned())
    );
}

#[test]
fn completed_upload_does_not_refresh_a_different_remote_directory() {
    let mut sftp = SftpBrowserState {
        open: true,
        path: "/home/other".to_owned(),
        ..SftpBrowserState::default()
    };
    let transfer_id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        transfer_id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/home/alice/upload.txt".to_owned(),
    )
    .expect("upload should be queued");
    sftp.start_transfer(
        transfer_id,
        "/home/alice/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );

    assert_eq!(sftp.finish_uploaded_transfer(transfer_id), None);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Completed);
    assert!(!sftp.loading);
}

#[test]
fn cancelled_upload_does_not_trigger_a_remote_refresh() {
    let mut sftp = SftpBrowserState {
        path: "/home/alice".to_owned(),
        ..SftpBrowserState::default()
    };
    let transfer_id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        transfer_id,
        "upload.txt".to_owned(),
        10,
        "/tmp/upload.txt".into(),
        "/home/alice/upload.txt".to_owned(),
    )
    .expect("upload should be queued");
    sftp.start_transfer(
        transfer_id,
        "/home/alice/upload.txt".to_owned(),
        "upload.txt".to_owned(),
        10,
    );
    assert!(sftp.request_transfer_cancel(transfer_id));
    sftp.finish_transfer(
        transfer_id,
        SftpTransferPhase::Cancelled,
        "Cancelled".to_owned(),
    );

    assert_eq!(sftp.finish_uploaded_transfer(transfer_id), None);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Cancelled);
}

#[test]
fn sftp_transfer_state_ignores_late_events_after_cancellation() {
    let mut sftp = SftpBrowserState::default();
    let transfer_id = Uuid::new_v4();

    sftp.queue_transfer(transfer_id, "report.txt".to_owned(), 100)
        .expect("transfer should be queued");
    assert!(sftp.request_transfer_cancel(transfer_id));

    sftp.start_transfer(
        transfer_id,
        "/home/alice/report.txt".to_owned(),
        "report.txt".to_owned(),
        100,
    );
    sftp.update_transfer_progress(transfer_id, 50, 100);
    assert!(!sftp.finish_downloaded_transfer(transfer_id, 100, "/tmp/report.txt".into()));

    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Cancelling);
    assert_eq!(sftp.transfers[0].downloaded_bytes, 0);
    sftp.finish_transfer(
        transfer_id,
        SftpTransferPhase::Cancelled,
        "Cancelled".to_owned(),
    );
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Cancelled);
}

#[test]
fn sftp_transfer_selection_counts_only_actionable_active_rows() {
    let mut sftp = SftpBrowserState::default();
    let downloading = Uuid::new_v4();
    let paused = Uuid::new_v4();
    let completed = Uuid::new_v4();
    let failed = Uuid::new_v4();

    for (id, name) in [
        (downloading, "downloading.txt"),
        (paused, "paused.txt"),
        (completed, "completed.txt"),
    ] {
        sftp.queue_transfer(id, name.to_owned(), 10)
            .expect("transfer should queue");
        sftp.start_transfer(id, format!("/home/alice/{name}"), name.to_owned(), 10);
    }
    assert!(sftp.request_transfer_pause(paused));
    assert!(sftp.pause_transfer(paused));
    assert!(sftp.finish_downloaded_transfer(completed, 10, "/tmp/completed.txt".into()));
    sftp.record_transfer_failure(failed, "failed.txt".to_owned(), "remote error".to_owned());

    for id in [downloading, paused] {
        assert!(sftp.toggle_transfer_selection(id, true));
    }
    assert!(!sftp.toggle_transfer_selection(completed, true));
    assert!(!sftp.toggle_transfer_selection(failed, true));
    let snapshot = sftp.snapshot(true);

    assert_eq!(snapshot.transfer_selected_active_count, 2);
    assert_eq!(snapshot.transfer_selected_pausable_count, 1);
    assert_eq!(snapshot.transfer_selected_resumable_count, 1);
    assert_eq!(
        sftp.selected_transfer_ids_for_active_page(),
        vec![downloading, paused]
    );
}

#[test]
fn windows_sftp_navigation_converts_pasted_paths_and_preserves_canonical_history() {
    let mut sftp = SftpBrowserState {
        path: "/G:/work".to_owned(),
        home: "/C:/Users/alice".to_owned(),
        ..SftpBrowserState::default()
    };
    let (_, requested) = sftp
        .begin_navigation(
            SftpNavigation::Direct,
            Some(r#" "D:\Other folder\结果" "#.to_owned()),
        )
        .expect("Windows pasted directory should be accepted");
    assert_eq!(requested, "/D:/Other folder/结果");
    assert_eq!(sftp.path, "/G:/work");
    sftp.complete_navigation(requested);
    let (_, previous) = sftp
        .begin_navigation(SftpNavigation::Back, None)
        .expect("canonical history");
    assert_eq!(previous, "/G:/work");
    sftp.complete_navigation(previous);
    let (_, next) = sftp
        .begin_navigation(SftpNavigation::Forward, None)
        .expect("canonical forward history");
    assert_eq!(next, "/D:/Other folder/结果");
    sftp.cancel_navigation();
    let (_, parent) = sftp
        .begin_navigation(SftpNavigation::Up, None)
        .expect("canonical parent");
    assert_eq!(parent, "/G:");
    sftp.cancel_navigation();

    sftp.path = "/srv/app".to_owned();
    sftp.home = "/home/alice".to_owned();
    let literal = r#""D:\literal\POSIX name""#;
    let (_, requested) = sftp
        .begin_navigation(SftpNavigation::Direct, Some(literal.to_owned()))
        .expect("POSIX literal name");
    assert_eq!(requested, literal);
}

#[test]
fn sftp_navigation_history_survives_failures_and_resets_forward_branch() {
    let mut sftp = SftpBrowserState {
        path: "/home/alice".to_owned(),
        ..SftpBrowserState::default()
    };

    assert_eq!(
        sftp.begin_navigation(SftpNavigation::Direct, Some("/var".to_owned()))
            .expect("direct navigation should be queued"),
        (1, "/var".to_owned())
    );
    sftp.complete_navigation("/var".to_owned());

    let _ = sftp
        .begin_navigation(SftpNavigation::Back, None)
        .expect("back navigation should be available");
    sftp.cancel_navigation();
    assert!(sftp.begin_navigation(SftpNavigation::Back, None).is_ok());
    sftp.complete_navigation("/home/alice".to_owned());

    assert!(sftp.begin_navigation(SftpNavigation::Forward, None).is_ok());
    sftp.cancel_navigation();
    assert!(sftp.begin_navigation(SftpNavigation::Forward, None).is_ok());
    sftp.complete_navigation("/var".to_owned());

    sftp.begin_navigation(SftpNavigation::Direct, Some("/tmp".to_owned()))
        .expect("new direct navigation should be queued");
    sftp.complete_navigation("/tmp".to_owned());
    assert!(
        sftp.begin_navigation(SftpNavigation::Forward, None)
            .is_err()
    );
}

#[test]
fn sftp_parent_navigation_uses_current_directory_and_commits_on_success() {
    let mut sftp = SftpBrowserState {
        path: "/srv/app/current".to_owned(),
        ..SftpBrowserState::default()
    };
    assert!(sftp.snapshot(true).can_go_up);
    let (_, parent) = sftp
        .begin_navigation(SftpNavigation::Up, None)
        .expect("parent navigation should start");
    assert_eq!(parent, "/srv/app");
    assert!(!sftp.snapshot(true).can_go_up);
    sftp.cancel_navigation();
    assert!(!sftp.snapshot(true).can_go_back);

    let (_, parent) = sftp
        .begin_navigation(SftpNavigation::Up, None)
        .expect("failed parent navigation remains available");
    sftp.complete_navigation(parent);
    assert!(sftp.snapshot(true).can_go_back);
    let (_, previous) = sftp
        .begin_navigation(SftpNavigation::Back, None)
        .expect("back should return to the child directory");
    assert_eq!(previous, "/srv/app/current");
    sftp.complete_navigation(previous);
    assert!(sftp.snapshot(true).can_go_forward);
    let (_, parent) = sftp
        .begin_navigation(SftpNavigation::Up, None)
        .expect("parent navigation starts a new history branch");
    sftp.complete_navigation(parent);
    assert!(!sftp.snapshot(true).can_go_forward);

    sftp.path = "/".to_owned();
    assert!(!sftp.snapshot(true).can_go_up);
    assert!(sftp.begin_navigation(SftpNavigation::Up, None).is_err());
}

#[test]
fn local_navigation_history_survives_failures_and_resets_forward_branch() {
    let mut local = LocalDirectoryState {
        path: "/Users/alice".to_owned(),
        ..LocalDirectoryState::default()
    };

    let (_, path) = local
        .begin_navigation(SftpNavigation::Direct, Some("/tmp".to_owned()))
        .expect("direct local navigation should be queued");
    assert_eq!(path, "/tmp");
    local.complete("/tmp".to_owned(), Vec::new(), false, 0);
    assert!(local.snapshot().can_go_back);

    let (_, path) = local
        .begin_navigation(SftpNavigation::Back, None)
        .expect("local back navigation should be available");
    assert_eq!(path, "/Users/alice");
    local.pending_navigation = None;
    local.loading = false;
    assert!(local.begin_navigation(SftpNavigation::Back, None).is_ok());
    local.complete("/Users/alice".to_owned(), Vec::new(), false, 0);
    assert!(local.snapshot().can_go_forward);

    local
        .begin_navigation(SftpNavigation::Direct, Some("/var".to_owned()))
        .expect("new direct local navigation should be queued");
    local.complete("/var".to_owned(), Vec::new(), false, 0);
    assert!(
        local
            .begin_navigation(SftpNavigation::Forward, None)
            .is_err()
    );
}

#[test]
fn local_refresh_preserves_back_and_forward_history() {
    let first = std::env::temp_dir()
        .join("axssh-history-first")
        .to_string_lossy()
        .into_owned();
    let second = std::env::temp_dir()
        .join("axssh-history-second")
        .to_string_lossy()
        .into_owned();
    let mut local = LocalDirectoryState {
        path: first.clone(),
        ..LocalDirectoryState::default()
    };

    local
        .begin_navigation(SftpNavigation::Direct, Some(second.clone()))
        .expect("new directory should start loading");
    local.complete(second.clone(), Vec::new(), false, 0);
    let (_, back) = local
        .begin_navigation(SftpNavigation::Back, None)
        .expect("back should return to the first directory");
    assert_eq!(back, first);
    local.complete(back, Vec::new(), false, 0);
    assert!(!local.snapshot().can_go_back);
    assert!(local.snapshot().can_go_forward);

    local
        .begin_navigation(SftpNavigation::Direct, Some(first.clone()))
        .expect("refresh should start loading");
    local.complete(first.clone(), Vec::new(), false, 0);
    assert!(!local.snapshot().can_go_back);
    assert!(local.snapshot().can_go_forward);

    let (_, forward) = local
        .begin_navigation(SftpNavigation::Forward, None)
        .expect("forward should remain available after refresh");
    assert_eq!(forward, second);
    local.complete(forward, Vec::new(), false, 0);
    assert!(local.snapshot().can_go_back);
    assert!(!local.snapshot().can_go_forward);
}

#[test]
fn sftp_refresh_after_download_targets_visible_local_directory() {
    let directory = std::env::temp_dir().join("axssh-refresh-local");
    let directory_text = directory.display().to_string();
    let mut first_load = LocalDirectoryState {
        loading: true,
        path: directory_text.clone(),
        ..LocalDirectoryState::default()
    };
    assert_eq!(
        first_load
            .begin_refresh_after_download(&directory.join("early.txt"))
            .expect("download during first listing should be queued"),
        None
    );
    first_load.complete(directory_text.clone(), Vec::new(), false, 0);
    assert!(first_load.begin_pending_auto_refresh().unwrap().is_some());

    let mut local = LocalDirectoryState {
        loaded: true,
        path: directory_text.clone(),
        ..LocalDirectoryState::default()
    };

    let first = local
        .begin_refresh_after_download(&directory.join("nested").join("file.txt"))
        .expect("download refresh should be valid")
        .expect("visible download should refresh");
    assert_eq!(first.1, directory_text);
    assert_eq!(
        local
            .begin_refresh_after_download(&directory.join("other.txt"))
            .expect("second download should be valid"),
        None
    );
    local.complete(directory_text.clone(), Vec::new(), false, 0);
    let follow_up = local
        .begin_pending_auto_refresh()
        .expect("pending local refresh should be valid")
        .expect("second download should trigger a final listing");
    assert!(follow_up.0 > first.0);
    local.complete(directory_text.clone(), Vec::new(), false, 0);
    assert_eq!(local.begin_pending_auto_refresh().unwrap(), None);
    assert!(!local.snapshot().can_go_back);

    let other = directory.with_file_name("axssh-refresh-other");
    assert_eq!(
        local
            .begin_refresh_after_download(&other.join("file.txt"))
            .expect("different directory should be valid"),
        None
    );
    local
        .begin_navigation(SftpNavigation::Direct, Some(other.display().to_string()))
        .expect("local navigation should start");
    assert_eq!(
        local
            .begin_refresh_after_download(&directory.join("late.txt"))
            .expect("late download should be valid"),
        None
    );
    local.complete(other.display().to_string(), Vec::new(), false, 0);
    assert_eq!(local.begin_pending_auto_refresh().unwrap(), None);
}

#[test]
fn sftp_local_watch_refresh_follows_displayed_directory() {
    let mut local = LocalDirectoryState {
        loaded: true,
        path: "/tmp/current".to_owned(),
        ..LocalDirectoryState::default()
    };
    assert!(local.mark_watcher_running());
    assert!(!local.mark_watcher_running());
    assert_eq!(
        local
            .begin_refresh_after_local_change("/tmp/other")
            .expect("unrelated watch event should be harmless"),
        None
    );

    let first = local
        .begin_refresh_after_local_change("/tmp/current")
        .expect("watched change should be valid")
        .expect("watched change should refresh the directory");
    assert_eq!(first.1, "/tmp/current");
    assert_eq!(
        local
            .begin_refresh_after_local_change("/tmp/current")
            .expect("busy watch change should be coalesced"),
        None
    );
    local.complete("/tmp/current".to_owned(), Vec::new(), false, 0);
    assert!(local.begin_pending_auto_refresh().unwrap().is_some());
    local.complete("/tmp/current".to_owned(), Vec::new(), false, 0);

    local
        .begin_navigation(SftpNavigation::Direct, Some("/tmp/other".to_owned()))
        .expect("navigation should start");
    assert_eq!(
        local
            .begin_refresh_after_local_change("/tmp/current")
            .expect("change during navigation should be queued"),
        None
    );
    local.complete("/tmp/other".to_owned(), Vec::new(), false, 0);
    assert_eq!(local.begin_pending_auto_refresh().unwrap(), None);
    local.mark_watcher_stopped();
    assert!(local.mark_watcher_running());
}

#[test]
fn local_parent_navigation_uses_displayed_directory_and_commits_on_success() {
    let root = std::env::temp_dir()
        .ancestors()
        .last()
        .expect("temporary directory has a root")
        .to_path_buf();
    let child = root.join("axssh-parent").join("child");
    let parent = child.parent().expect("child has a parent");
    let mut local = LocalDirectoryState {
        path: child.to_string_lossy().into_owned(),
        ..LocalDirectoryState::default()
    };
    assert!(local.snapshot().can_go_up);
    let (_, requested) = local
        .begin_navigation(SftpNavigation::Up, None)
        .expect("parent navigation should start");
    assert_eq!(requested, parent.to_string_lossy());
    assert!(!local.snapshot().can_go_up);
    local.fail("permission denied".to_owned());
    assert!(!local.snapshot().can_go_back);

    let (_, requested) = local
        .begin_navigation(SftpNavigation::Up, None)
        .expect("failed parent navigation remains available");
    local.complete(requested, Vec::new(), false, 0);
    assert!(local.snapshot().can_go_back);
    let (_, previous) = local
        .begin_navigation(SftpNavigation::Back, None)
        .expect("back should return to the child directory");
    assert_eq!(previous, child.to_string_lossy());
    local.complete(previous, Vec::new(), false, 0);
    assert!(local.snapshot().can_go_forward);
    let (_, requested) = local
        .begin_navigation(SftpNavigation::Up, None)
        .expect("parent navigation starts a new history branch");
    local.complete(requested, Vec::new(), false, 0);
    assert!(!local.snapshot().can_go_forward);

    local.path = root.to_string_lossy().into_owned();
    assert!(!local.snapshot().can_go_up);
    assert!(local.begin_navigation(SftpNavigation::Up, None).is_err());
}

#[test]
fn local_refresh_keeps_visible_selection_available_for_upload() {
    let directory = std::env::temp_dir().join(format!("ax-ssh-local-refresh-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("create local fixture directory");
    std::fs::write(directory.join("selected.txt"), b"upload").expect("create local fixture");
    let listing = crate::app::local_files::read_local_directory(
        directory.to_str().expect("fixture path is UTF-8"),
    )
    .expect("list local fixture");
    let path = listing.path;
    let mut local = LocalDirectoryState {
        path: path.clone(),
        ..LocalDirectoryState::default()
    };
    assert!(!local.snapshot().loaded);
    local.complete(path.clone(), listing.entries, false, 0);
    assert!(local.snapshot().loaded);
    assert!(local.upload_selection_ready());
    let selected = local.entries[0].path.clone();
    assert!(local.toggle_selection(&selected, true));

    local
        .begin_navigation(SftpNavigation::Direct, Some(path.clone()))
        .expect("same directory refresh should start");
    assert!(local.upload_selection_ready());
    assert!(local.entries.iter().any(|entry| entry.path == selected));
    assert!(local.selected.contains(&selected));
    local.fail("refresh failed".to_owned());
    assert!(local.upload_selection_ready());

    local
        .begin_navigation(SftpNavigation::Direct, Some(format!("{path}/other")))
        .expect("different directory navigation should start");
    assert!(!local.upload_selection_ready());
    local.fail("navigation failed".to_owned());
    assert!(local.upload_selection_ready());
    assert!(local.entries.iter().any(|entry| entry.path == selected));

    let (stale_request_id, _) = local
        .begin_navigation(SftpNavigation::Direct, Some(path.clone()))
        .expect("refresh before reconnect should start");
    let mut sftp = SftpBrowserState {
        open: true,
        path: "/remote/current".to_owned(),
        local,
        ..SftpBrowserState::default()
    };
    sftp.reset();
    assert!(!sftp.open);
    assert!(sftp.path.is_empty());
    assert_eq!(sftp.local.path, path);
    assert!(sftp.local.loaded);
    assert!(!sftp.local.loading);
    assert_ne!(sftp.local.request_id, stale_request_id);
    assert!(sftp.local.upload_selection_ready());
    assert!(sftp.local.selected.contains(&selected));
    assert!(
        sftp.local
            .entries
            .iter()
            .any(|entry| entry.path == selected)
    );
    std::fs::remove_dir_all(directory).expect("remove local fixture");
}

#[test]
fn sftp_selection_tracks_rows_and_select_all() {
    let mut sftp = SftpBrowserState {
        entries: Arc::new(vec![
            SftpEntry {
                name: "one.txt".to_owned(),
                path: "/home/alice/one.txt".to_owned(),
                is_dir: false,
                is_symlink: false,
                size: 1,
                modified: None,
            },
            SftpEntry {
                name: "two.txt".to_owned(),
                path: "/home/alice/two.txt".to_owned(),
                is_dir: false,
                is_symlink: false,
                size: 2,
                modified: None,
            },
        ]),
        ..SftpBrowserState::default()
    };

    assert!(sftp.toggle_selection("/home/alice/one.txt", true));
    assert_eq!(sftp.selected_count(), 1);
    assert!(!sftp.all_selected());
    sftp.select_all(true);
    assert!(sftp.all_selected());
    sftp.select_all(false);
    assert_eq!(sftp.selected_count(), 0);
    assert!(!sftp.toggle_selection("/home/alice/missing.txt", true));
}

#[test]
fn sftp_append_matches_full_sort_and_preserves_previous_snapshots() {
    let entries: Vec<_> = ["a", "Z", "A", "é", "É", "abc", "10", "中"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| SftpEntry {
            name: name.into(),
            path: format!("/{name}"),
            is_dir: false,
            is_symlink: false,
            size: (i % 3) as u64,
            modified: (i % 2 == 0).then_some(i as u32),
        })
        .collect();
    for column in [
        SftpSortColumn::Name,
        SftpSortColumn::Size,
        SftpSortColumn::Modified,
    ] {
        for descending in [true, false] {
            let sort = SftpSortState { column, descending };
            let mut browser = SftpBrowserState {
                sort,
                ..Default::default()
            };
            browser.apply_entries(entries[..3].to_vec(), false);
            browser.select_all(true);
            let before = browser.snapshot(true);
            assert!(Arc::ptr_eq(&before.entries, &browser.entries));
            browser.apply_entries(entries[3..].to_vec(), true);
            assert_eq!(before.entries.len(), 3);
            assert!(Arc::ptr_eq(&before.selected, &browser.selected));
            assert_eq!(browser.selected_count(), 3);
            assert!(!browser.all_selected());
            let mut full = SftpBrowserState {
                sort,
                ..Default::default()
            };
            full.apply_entries(entries.clone(), false);
            assert_eq!(browser.entries, full.entries);
            browser.apply_entries(entries[2..].to_vec(), false);
            assert_eq!(before.selected.len(), 3);
            assert_eq!(*browser.selected, HashSet::from(["/A".to_owned()]));
        }
    }
}

#[test]
fn sftp_file_sort_defaults_to_newest_modified_first() {
    let sort = SftpSortState::default();
    assert_eq!(sort.column, SftpSortColumn::Modified);
    assert!(sort.descending);
}

#[test]
fn local_directory_snapshot_is_complete_and_keeps_global_sort_order() {
    let directory = std::env::temp_dir().join(format!("ax-ssh-local-pages-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("test directory should be created");
    for index in 0..501 {
        std::fs::create_dir(directory.join(format!("entry-{index:03}")))
            .expect("test entry should be created");
    }

    let listing = crate::app::local_files::read_local_directory(&directory.display().to_string())
        .expect("test directory should be listed");
    let mut local = LocalDirectoryState::default();
    assert!(local.sort.toggle_column("name"));
    local.complete(
        listing.path,
        listing.entries,
        listing.truncated,
        listing.skipped_entries,
    );

    assert_eq!(local.entries.len(), 501);
    assert!(!local.has_more);
    assert_eq!(local.entries[0].name, "entry-000");
    assert!(!local.load_more());

    std::fs::remove_dir_all(&directory).expect("test directory should be removed");
}

#[test]
fn local_directory_refresh_retains_selection_in_complete_snapshot() {
    let directory = std::env::temp_dir().join(format!("ax-ssh-local-selection-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("test directory should be created");
    for index in 0..251 {
        std::fs::create_dir(directory.join(format!("entry-{index:03}")))
            .expect("test entry should be created");
    }

    let listing = crate::app::local_files::read_local_directory(&directory.display().to_string())
        .expect("test directory should be listed");
    let pending_path = listing
        .entries
        .iter()
        .find(|entry| entry.name == "entry-250")
        .expect("last entry should be listed")
        .path
        .clone();
    let mut local = LocalDirectoryState::default();
    assert!(local.sort.toggle_column("name"));
    local.complete(
        listing.path,
        listing.entries,
        listing.truncated,
        listing.skipped_entries,
    );
    assert!(local.toggle_selection(&pending_path, true));

    let refreshed = crate::app::local_files::read_local_directory(&directory.display().to_string())
        .expect("test directory should be relisted");
    local.complete(
        refreshed.path,
        refreshed.entries,
        refreshed.truncated,
        refreshed.skipped_entries,
    );
    assert!(local.selected.contains(&pending_path));
    assert!(local.entries.iter().any(|entry| entry.path == pending_path));
    assert!(!local.has_more);
    assert!(!local.load_more());

    std::fs::remove_dir_all(&directory).expect("test directory should be removed");
}

#[test]
fn sftp_tab_is_a_separate_ssh_target() {
    let mut state = test_state();
    let mut profile = SessionProfile::new("server", "server.example", "alice");
    profile
        .ssh_mut()
        .expect("profile should use SSH")
        .sftp_local_path = "/tmp/axssh-sftp-default".into();

    let terminal = state.open_terminal_tab(&profile);
    let sftp = state.open_sftp_tab(&profile);

    assert_eq!(state.tab_summaries()[0].kind, "terminal");
    assert_eq!(state.tab_summaries()[1].kind, "sftp");
    assert_eq!(
        state
            .terminal(sftp)
            .and_then(TerminalTabState::ssh_route)
            .map(|(profile_id, _)| profile_id),
        Some(profile.id)
    );
    assert_eq!(
        state
            .terminal(sftp)
            .map(TerminalTabState::connection_target),
        Some(ConnectionTarget::Sftp)
    );
    assert!(state.terminal(sftp).is_some_and(TerminalTabState::is_sftp));
    assert!(
        state
            .terminal(sftp)
            .is_some_and(|terminal| terminal.terminal.is_none())
    );
    assert!(
        state
            .terminal(terminal)
            .is_some_and(|terminal| terminal.terminal.is_some())
    );
    assert_eq!(
        state
            .terminal(terminal)
            .map(TerminalTabState::connection_target),
        Some(ConnectionTarget::Terminal)
    );

    let snapshot = state.active_snapshot().sftp;
    assert_eq!(snapshot.local.path, "/tmp/axssh-sftp-default");
    assert!(!snapshot.local.loading);
    assert!(snapshot.local.entries.is_empty());
}

#[test]
fn ssh_sftp_shortcut_pairs_duplicate_profiles_by_runtime_tab() {
    let mut state = test_state();
    let profile = SessionProfile::new("server", "server.example", "alice");
    let first_terminal = state.open_terminal_tab(&profile);
    let second_terminal = state.open_terminal_tab(&profile);

    assert!(state.activate_tab(first_terminal));
    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Connect {
            profile_id: profile.id,
            target: ConnectionTarget::Sftp,
            companion_tab_id: first_terminal,
        })
    );
    let first_sftp = state.open_sftp_tab_with_companion(&profile, Some(first_terminal));
    assert_eq!(
        state
            .tab_summaries()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        vec![first_terminal, first_sftp, second_terminal]
    );

    assert!(state.activate_tab(second_terminal));
    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Connect {
            profile_id: profile.id,
            target: ConnectionTarget::Sftp,
            companion_tab_id: second_terminal,
        })
    );
}

#[test]
fn ssh_sftp_shortcut_activates_existing_companion_in_both_directions() {
    let mut state = test_state();
    let profile = SessionProfile::new("server", "server.example", "alice");
    let terminal = state.open_terminal_tab(&profile);
    let sftp = state.open_sftp_tab_with_companion(&profile, Some(terminal));

    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Activated(terminal))
    );
    assert_eq!(state.active_tab_id(), Some(terminal));
    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Activated(sftp))
    );
    assert_eq!(state.active_tab_id(), Some(sftp));
    assert_eq!(state.tab_summaries().len(), 2);
}

#[test]
fn targeted_sftp_companion_path_stays_on_the_runtime_tab() {
    let mut state = test_state();
    let profile = SessionProfile::new("server", "server.example", "alice");
    let terminal = state.open_terminal_tab(&profile);
    let sftp = state.open_sftp_tab_with_companion_at_path(
        &profile,
        Some(terminal),
        Some("/srv/releases".to_owned()),
    );

    assert_eq!(state.sftp_companion_id(terminal), Some(sftp));
    assert_eq!(
        state
            .terminal(sftp)
            .and_then(|terminal| terminal.sftp_initial_path.as_deref()),
        Some("/srv/releases")
    );
    assert!(
        state
            .terminal(terminal)
            .is_some_and(|terminal| terminal.sftp_initial_path.is_none())
    );
}

#[test]
fn standalone_sftp_shortcut_plans_an_adjacent_terminal_companion() {
    let mut state = test_state();
    let profile = SessionProfile::new("server", "server.example", "alice");
    let sftp = state.open_sftp_tab(&profile);

    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Connect {
            profile_id: profile.id,
            target: ConnectionTarget::Terminal,
            companion_tab_id: sftp,
        })
    );
    let terminal = state.open_terminal_tab_with_companion(&profile, Some(sftp));
    assert_eq!(
        state
            .tab_summaries()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>(),
        vec![terminal, sftp]
    );
    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Activated(sftp))
    );
}

#[test]
fn closing_a_companion_unlinks_the_surviving_tab() {
    let mut state = test_state();
    let profile = SessionProfile::new("server", "server.example", "alice");
    let terminal = state.open_terminal_tab(&profile);
    let sftp = state.open_sftp_tab_with_companion(&profile, Some(terminal));

    state.close_tab(terminal).expect("terminal should close");
    assert_eq!(state.active_tab_id(), Some(sftp));
    assert_eq!(
        state.switch_ssh_sftp_tab(),
        Some(SshSftpNavigation::Connect {
            profile_id: profile.id,
            target: ConnectionTarget::Terminal,
            companion_tab_id: sftp,
        })
    );
}

#[test]
fn reconnect_state_is_bounded_and_generation_cancellable() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
    let generation = terminal.reconnect_generation();
    for expected in 1..=TerminalTabState::MAX_RECONNECT_ATTEMPTS {
        assert_eq!(terminal.begin_reconnect(), Some((generation, expected)));
        assert!(terminal.finish_reconnect_attempt(generation));
    }
    assert_eq!(terminal.begin_reconnect(), None);
    terminal.reconnect_attempt = 0;
    terminal.reconnecting = false;
    terminal.cancel_reconnect();
    assert!(!terminal.reconnect_current(generation));
}

#[test]
fn reconnect_does_not_replace_terminal_buffer() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"preserved output");
    let before = terminal.terminal.as_mut().expect("model").snapshot();
    terminal.begin_reconnect();
    terminal.finish_reconnect_attempt(terminal.reconnect_generation());
    let after = terminal.terminal.as_mut().expect("model").snapshot();
    assert_eq!(before.lines, after.lines);
}

#[test]
fn control_only_terminal_output_skips_ui_publication_but_cursor_changes_do_not() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");

    assert!(terminal.terminal_snapshot_for_ui().is_some());
    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[31m");
    assert!(
        !terminal.prepare_terminal_output_snapshot(),
        "an attribute-only control sequence must not schedule a redraw"
    );

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[2C");
    assert!(
        terminal.prepare_terminal_output_snapshot(),
        "cursor movement remains a visible update"
    );
    let snapshot = terminal
        .terminal_snapshot_for_ui()
        .expect("pending cursor snapshot should be retained for the UI");
    assert_eq!(snapshot.cursor_column, 2);
}

#[test]
fn pending_terminal_snapshot_merges_later_dirty_rows_before_ui_consumes_it() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");

    assert!(terminal.terminal_snapshot_for_ui().is_some());
    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[1;1Hfirst");
    assert!(terminal.prepare_terminal_output_snapshot());
    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[2;1Hsecond");

    let snapshot = terminal
        .terminal_snapshot_for_ui()
        .expect("latest coalesced snapshot should be available");
    assert!(snapshot.dirty_rows.contains(&0));
    assert!(snapshot.dirty_rows.contains(&1));
}

#[test]
fn synchronized_output_keeps_the_last_published_terminal_frame() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"before");
    let before = terminal
        .terminal_snapshot_for_ui()
        .expect("initial terminal frame should be available");

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[?2026h\x1b[2J\x1b[Hafter");
    assert!(
        !terminal.prepare_terminal_output_snapshot(),
        "synchronized intermediate redraws must not enter the UI queue"
    );
    let held = terminal
        .terminal_snapshot_for_ui()
        .expect("the last published frame should remain available");
    assert_eq!(held.lines, before.lines);

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[?2026l");
    assert!(terminal.prepare_terminal_output_snapshot());
    let after = terminal
        .terminal_snapshot_for_ui()
        .expect("completed redraw should be available");
    assert_ne!(after.lines, before.lines);
}

#[test]
fn cursor_visibility_publishes_hidden_redraw_without_a_grace_period() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.connected = true;
    process_terminal_output(terminal, b"before\x1b[2 q").expect("steady cursor");
    assert!(terminal.prepare_terminal_output_snapshot());
    let before = terminal.terminal_snapshot_for_ui().expect("initial frame");
    assert!(before.cursor_visible);
    assert!(!before.cursor_blinking);

    process_terminal_output(terminal, b"\x1b[2;1Hpending").expect("pending row");
    assert!(terminal.prepare_terminal_output_snapshot());
    let effects =
        process_terminal_output(terminal, b"\x1b[?25l\x1b[1;1Hafter").expect("hidden redraw");
    assert!(effects.presentation_hold.is_none());
    assert!(terminal.prepare_terminal_output_snapshot());
    let hidden = terminal.terminal_snapshot_for_ui().expect("hidden frame");
    assert!(!hidden.cursor_visible);
    assert_ne!(hidden.lines, before.lines);
    assert!(hidden.dirty_rows.contains(&0));
    assert!(hidden.dirty_rows.contains(&1));

    process_terminal_output(terminal, b"\x1b[3;1Hlast\x1b[?25h").expect("restored cursor");
    assert!(terminal.prepare_terminal_output_snapshot());
    let after = terminal.terminal_snapshot_for_ui().expect("visible frame");
    assert!(after.cursor_visible);
    assert!(!after.cursor_blinking);
    assert_eq!((after.cursor_row, after.cursor_column), (2, 4));
    assert_eq!(after.lines[0], hidden.lines[0]);
    assert_eq!(after.lines[1], hidden.lines[1]);
}

#[test]
fn screen_reverse_without_new_text_publishes_blank_canvas_and_unchanged_copy() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).unwrap();
    terminal.connected = true;
    assert!(terminal.prepare_terminal_output_snapshot());
    let before = terminal.terminal_snapshot_for_ui().unwrap();
    assert!(before.lines.iter().all(|line| line.runs.is_empty()));
    process_terminal_output(terminal, b"\x1b[?5h").unwrap();
    assert!(
        terminal.prepare_terminal_output_snapshot(),
        "blank canvas modes must be admitted"
    );
    let after = terminal.terminal_snapshot_for_ui().unwrap();
    assert_ne!(after.background_color, before.background_color);
    assert!(after.lines.iter().all(|line| line.runs.is_empty()));
    assert!(
        before
            .lines
            .iter()
            .zip(&after.lines)
            .all(|(left, right)| Arc::ptr_eq(left, right)),
        "canvas changes retain the empty row snapshots"
    );
    assert_eq!(terminal.terminal.as_ref().unwrap().contents(), "");
    assert!(
        !terminal.prepare_terminal_output_snapshot(),
        "unchanged frames are coalesced"
    );
    process_terminal_output(terminal, b"\x1b[?5l").unwrap();
    assert!(terminal.prepare_terminal_output_snapshot());
    let restored = terminal.terminal_snapshot_for_ui().unwrap();
    assert_eq!(restored.background_color, before.background_color);
}

#[tokio::test(start_paused = true)]
async fn redraw_sustained_output_waits_for_late_cursor_restoration() {
    for first in [
        b"\x1b[22;13H2".as_slice(),
        b"\x1b[?25l\x1b[22;13H2\x1b[?25h".as_slice(),
        b"\x1b[?25l\x1b[22;13H2".as_slice(),
    ] {
        let mut state = test_state();
        let profile = SessionProfile::new_telnet("console", "127.0.0.1");
        let tab_id = state.open_terminal_tab(&profile);
        let terminal = state.terminal_mut(tab_id).expect("terminal");
        process_terminal_output(terminal, b"\x1b[24;3H").expect("input cursor");
        assert!(terminal.prepare_terminal_output_snapshot());
        let before = terminal.terminal_snapshot_for_ui().expect("input frame");

        let mut presentation = TerminalPresentation::new();
        presentation.record_output(None, None);
        presentation.wait_until_ready(tab_id).await;
        tokio::time::advance(Duration::from_millis(30)).await;
        let started_at = tokio::time::Instant::now();
        let effects = process_terminal_output(terminal, first).expect("status fragment");
        presentation.record_output(None, effects.presentation_hold);
        assert!(
            tokio::time::timeout(
                Duration::from_millis(8),
                presentation.wait_until_ready(tab_id),
            )
            .await
            .is_err(),
            "a past frame deadline must not publish the first fragment immediately"
        );
        let held = terminal
            .terminal_snapshot_for_ui()
            .expect("unrelated refresh");
        assert_eq!((held.cursor_row, held.cursor_column), (23, 2));
        assert_eq!(held.lines, before.lines);

        let effects =
            process_terminal_output(terminal, b"\x1b[24;3H\x1b[?25h").expect("cursor restoration");
        presentation.record_output(None, effects.presentation_hold);
        tokio::time::timeout(
            Duration::from_millis(26),
            presentation.wait_until_ready(tab_id),
        )
        .await
        .expect("bounded redraw deadline");
        assert!(tokio::time::Instant::now() - started_at <= Duration::from_millis(34));
        assert!(terminal.prepare_terminal_output_snapshot());
        let after = terminal.terminal_snapshot_for_ui().expect("restored frame");
        assert_eq!(
            (after.cursor_row, after.cursor_column, after.cursor_visible),
            (23, 2, true)
        );
        assert_ne!(after.lines, before.lines);
    }
}

#[tokio::test(start_paused = true)]
async fn redraw_fragments_crossing_the_first_frame_deadline_are_coalesced() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    process_terminal_output(terminal, b"\x1b[24;3H").expect("input cursor");
    assert!(terminal.prepare_terminal_output_snapshot());
    terminal.terminal_snapshot_for_ui().expect("input frame");

    let mut presentation = TerminalPresentation::new();
    let started_at = tokio::time::Instant::now();
    let effects = process_terminal_output(terminal, b"\x1b[22;13H2").expect("first fragment");
    presentation.record_output(None, effects.presentation_hold);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(12),
            presentation.wait_until_ready(tab_id)
        )
        .await
        .is_err()
    );
    let effects = process_terminal_output(terminal, b"3").expect("second fragment");
    presentation.record_output(None, effects.presentation_hold);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(8),
            presentation.wait_until_ready(tab_id)
        )
        .await
        .is_err(),
        "a later fragment must be allowed to move the soft deadline beyond the first frame"
    );
    let effects = process_terminal_output(terminal, b"\x1b[24;3H").expect("cursor restoration");
    presentation.record_output(None, effects.presentation_hold);
    tokio::time::timeout(
        Duration::from_millis(14),
        presentation.wait_until_ready(tab_id),
    )
    .await
    .expect("continuous fragments still have a hard deadline");
    assert!(tokio::time::Instant::now() - started_at <= Duration::from_millis(34));
    assert!(terminal.prepare_terminal_output_snapshot());
    let after = terminal.terminal_snapshot_for_ui().expect("restored frame");
    assert_eq!((after.cursor_row, after.cursor_column), (23, 2));
}

#[test]
fn redraw_latest_admitted_snapshot_replaces_an_older_pending_frame() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.terminal_snapshot_for_ui().expect("initial frame");
    process_terminal_output(terminal, b"\x1b[1;1Hfirst").expect("first admitted update");
    assert!(terminal.prepare_terminal_output_snapshot());
    process_terminal_output(terminal, b"\x1b[2;1Hsecond\x1b[24;3H").expect("restored update");
    assert!(terminal.prepare_terminal_output_snapshot());
    process_terminal_output(terminal, b"\x1b[3;1Hlater").expect("unadmitted fragment");

    let ready = terminal
        .terminal_snapshot_for_ui()
        .expect("latest admitted frame");
    assert_eq!((ready.cursor_row, ready.cursor_column), (23, 2));
    assert!(ready.dirty_rows.contains(&0));
    assert!(ready.dirty_rows.contains(&1));
    assert!(terminal.prepare_terminal_output_snapshot());
    let next = terminal.terminal_snapshot_for_ui().expect("next frame");
    assert_eq!(next.lines[0], ready.lines[0]);
    assert_eq!(next.lines[1], ready.lines[1]);
    assert_ne!(next.lines[2], ready.lines[2]);
    assert!(next.dirty_rows.contains(&2));
}

#[tokio::test(start_paused = true)]
async fn output_frame_merges_later_cursor_restore_and_blocks_unrelated_refreshes() {
    for first in [
        b"\x1b[22;13H2".as_slice(),
        b"\x1b[?25l\x1b[22;13H2\x1b[?25h".as_slice(),
        b"\x1b[?25l\x1b[22;13H2".as_slice(),
    ] {
        let mut state = test_state();
        let profile = SessionProfile::new_telnet("console", "127.0.0.1");
        let tab_id = state.open_terminal_tab(&profile);
        let terminal = state.terminal_mut(tab_id).expect("terminal");
        terminal.connected = true;
        terminal
            .terminal
            .as_mut()
            .expect("model")
            .process(b"\x1b[24;3H");
        let before = terminal.terminal_snapshot_for_ui().expect("input frame");
        let mut presentation = TerminalPresentation::new();
        let started_at = tokio::time::Instant::now();
        let effects = process_terminal_output(terminal, first).expect("status fragment");
        presentation.record_output(None, effects.presentation_hold);
        assert!(
            tokio::time::timeout(
                Duration::from_millis(8),
                presentation.wait_until_ready(tab_id)
            )
            .await
            .is_err(),
            "a transport chunk is not a complete redraw"
        );
        let held = terminal
            .terminal_snapshot_for_ui()
            .expect("unrelated refresh");
        assert_eq!((held.cursor_row, held.cursor_column), (23, 2));
        assert_eq!(held.lines, before.lines);

        let effects = process_terminal_output(terminal, b"\x1b[24;3H\x1b[?25h")
            .expect("later cursor restoration");
        presentation.record_output(None, effects.presentation_hold);
        tokio::time::timeout(
            Duration::from_millis(26),
            presentation.wait_until_ready(tab_id),
        )
        .await
        .expect("bounded frame deadline");
        assert!(tokio::time::Instant::now() - started_at <= Duration::from_millis(34));
        assert!(terminal.prepare_terminal_output_snapshot());
        let after = terminal.terminal_snapshot_for_ui().expect("complete frame");
        assert_eq!(
            (after.cursor_row, after.cursor_column, after.cursor_visible),
            (23, 2, true)
        );
        assert_ne!(after.lines, before.lines);
    }
}

#[tokio::test(start_paused = true)]
async fn output_frame_releases_real_cursor_moves_and_persistent_hidden_output() {
    for (bytes, visible) in [
        (b"\x1b[10;12H".as_slice(), true),
        (b"\x1b[?25l\x1b[10;12H".as_slice(), false),
    ] {
        let mut state = test_state();
        let profile = SessionProfile::new_telnet("console", "127.0.0.1");
        let tab_id = state.open_terminal_tab(&profile);
        let terminal = state.terminal_mut(tab_id).expect("terminal");
        terminal.terminal_snapshot_for_ui().expect("initial frame");
        let mut presentation = TerminalPresentation::new();
        let effects = process_terminal_output(terminal, bytes).expect("cursor update");
        assert!(
            effects.presentation_hold.is_none(),
            "visibility is not a sync transaction"
        );
        presentation.record_output(None, effects.presentation_hold);
        tokio::time::timeout(
            Duration::from_millis(20),
            presentation.wait_until_ready(tab_id),
        )
        .await
        .expect("output is released without another chunk or a show-cursor command");
        assert!(terminal.prepare_terminal_output_snapshot());
        let after = terminal
            .terminal_snapshot_for_ui()
            .expect("new cursor frame");
        assert_eq!(
            (after.cursor_row, after.cursor_column, after.cursor_visible),
            (9, 11, visible)
        );
        assert!(!presentation.has_pending_output());
    }
}

#[test]
fn output_frame_keeps_later_unadmitted_fragments_out_of_a_ready_ui_snapshot() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    let before = terminal.terminal_snapshot_for_ui().expect("initial frame");
    process_terminal_output(terminal, b"\x1b[1;1Hfirst").expect("first frame");
    assert!(terminal.prepare_terminal_output_snapshot());
    process_terminal_output(terminal, b"\x1b[2;1Hlater").expect("next frame fragment");
    let ready = terminal
        .terminal_snapshot_for_ui()
        .expect("already admitted frame");
    assert_eq!((ready.cursor_row, ready.cursor_column), (0, 5));
    assert_eq!(ready.lines[1], before.lines[1]);
    assert_eq!(
        terminal
            .terminal_snapshot_for_ui()
            .expect("unrelated refresh")
            .lines,
        ready.lines
    );
    assert!(terminal.prepare_terminal_output_snapshot());
    let next = terminal
        .terminal_snapshot_for_ui()
        .expect("next admitted frame");
    assert_eq!(next.lines[0], ready.lines[0]);
    assert_ne!(next.lines[1], before.lines[1]);
    assert!(
        next.dirty_rows.contains(&1),
        "later damage must not be lost"
    );
}

#[test]
fn cursor_visibility_changes_do_not_create_presentation_deadlines() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.connected = true;
    terminal.terminal_snapshot_for_ui().expect("initial frame");
    for (bytes, visible) in [
        (b"\x1b[?25l".as_slice(), false),
        (b"hidden".as_slice(), false),
        (b"\x1b[?25h".as_slice(), true),
        (b"\x1b[?25l".as_slice(), false),
    ] {
        assert!(
            process_terminal_output(terminal, bytes)
                .expect("visibility update")
                .presentation_hold
                .is_none()
        );
        assert!(terminal.prepare_terminal_output_snapshot());
        assert_eq!(
            terminal
                .terminal_snapshot_for_ui()
                .expect("frame")
                .cursor_visible,
            visible
        );
    }
}

#[test]
fn cursor_visibility_in_initial_frames_and_scrollback_follows_the_model() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.connected = true;
    process_terminal_output(terminal, b"\x1b[?25lhidden").expect("initial hidden output");
    assert!(terminal.prepare_terminal_output_snapshot());
    assert!(
        !terminal
            .terminal_snapshot_for_ui()
            .expect("first frame")
            .cursor_visible
    );
    process_terminal_output(terminal, b"\x1b[?25h").expect("show");
    terminal.prepare_terminal_output_snapshot();
    let model = terminal.terminal.as_mut().expect("model");
    model.resize(20, 3);
    model.process(b"\r\n1\r\n2\r\n3\r\n4\r\n5");
    assert!(model.scroll(1));
    assert!(
        !terminal
            .terminal_snapshot_for_ui()
            .expect("scrollback")
            .cursor_visible
    );
    process_terminal_output(terminal, b"\x1b[?25lmore\x1b[?25h").expect("scrollback output");
    terminal.prepare_terminal_output_snapshot();
    assert!(
        !terminal
            .terminal_snapshot_for_ui()
            .expect("scrollback frame")
            .cursor_visible
    );
}

#[test]
fn synchronized_output_holds_cursor_visibility_and_position_until_end() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.connected = true;
    process_terminal_output(terminal, b"\x1b[3;5H").expect("initial cursor");
    assert!(terminal.prepare_terminal_output_snapshot());
    let before = terminal.terminal_snapshot_for_ui().expect("initial frame");

    let effects = process_terminal_output(terminal, b"\x1b[?2026h\x1b[?25l\x1b[Hpartial")
        .expect("sync begin");
    assert!(effects.presentation_hold.is_some());
    assert!(terminal.terminal_for_visible_cells().is_none());
    assert!(!terminal.prepare_terminal_output_snapshot());
    let held = terminal.terminal_snapshot_for_ui().expect("held frame");
    assert_eq!(held.lines, before.lines);
    assert_eq!(
        (held.cursor_row, held.cursor_column, held.cursor_visible),
        (
            before.cursor_row,
            before.cursor_column,
            before.cursor_visible
        )
    );

    let effects = process_terminal_output(terminal, b"\x1b[?25h").expect("show inside sync");
    assert!(effects.presentation_hold.is_some());
    assert!(!terminal.prepare_terminal_output_snapshot());
    let effects = process_terminal_output(terminal, b"\x1b[3;5H\x1b[?2026l").expect("sync end");
    assert!(effects.presentation_hold.is_none());
    assert!(terminal.terminal_for_visible_cells().is_none());
    assert!(terminal.prepare_terminal_output_snapshot());
    assert!(terminal.terminal_for_visible_cells().is_none());
    let after = terminal.terminal_snapshot_for_ui().expect("complete frame");
    assert!(terminal.terminal_for_visible_cells().is_some());
    assert!(after.cursor_visible);
    assert_eq!((after.cursor_row, after.cursor_column), (2, 4));
    assert_ne!(after.lines, before.lines);
}

#[test]
fn synchronized_output_timeout_publishes_the_latest_terminal_frame() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.connected = true;
    process_terminal_output(terminal, b"before").expect("initial output");
    assert!(terminal.prepare_terminal_output_snapshot());
    let before = terminal.terminal_snapshot_for_ui().expect("initial frame");

    process_terminal_output(terminal, b"\x1b[?2026h\x1b[2J\x1b[Hafter")
        .expect("synchronized output");
    assert!(!terminal.prepare_terminal_output_snapshot());
    assert_eq!(
        terminal
            .terminal_snapshot_for_ui()
            .expect("held frame")
            .lines,
        before.lines
    );

    std::thread::sleep(std::time::Duration::from_millis(175));
    assert!(terminal.prepare_terminal_output_snapshot());
    let after = terminal
        .terminal_snapshot_for_ui()
        .expect("timed out frame");
    assert!(
        terminal
            .terminal
            .as_ref()
            .expect("model")
            .synchronized_output_remaining()
            .is_none()
    );
    assert_ne!(after.lines, before.lines);
    assert!(
        terminal
            .terminal
            .as_ref()
            .expect("model")
            .contents()
            .starts_with("after")
    );
}

#[test]
fn synchronized_output_without_visual_damage_restores_cell_interactions() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    terminal.terminal_snapshot_for_ui().expect("initial frame");

    let effects = process_terminal_output(terminal, b"\x1b[?2026h\x1b[?2026l")
        .expect("complete synchronization");
    assert!(effects.presentation_hold.is_none());
    assert!(terminal.terminal_for_visible_cells().is_none());
    assert!(!terminal.prepare_terminal_output_snapshot());
    assert!(terminal.terminal_for_visible_cells().is_some());
}

#[test]
fn synchronized_redraw_keeps_cursor_state_at_every_byte_split() {
    let frame = b"\x1b[?2026h\x1b[?25l\x1b[22;13H23\x1b[24;3H\x1b[?25h\x1b[?2026l";
    for split in 0..=frame.len() {
        let mut state = test_state();
        let profile = SessionProfile::new_telnet("console", "127.0.0.1");
        let tab_id = state.open_terminal_tab(&profile);
        let terminal = state.terminal_mut(tab_id).expect("terminal");
        process_terminal_output(terminal, b"\x1b[24;3H").expect("initial cursor");
        assert!(terminal.prepare_terminal_output_snapshot());
        terminal.terminal_snapshot_for_ui().expect("initial frame");
        for bytes in [&frame[..split], &frame[split..]] {
            process_terminal_output(terminal, bytes).expect("frame fragment");
            terminal.prepare_terminal_output_snapshot();
            let snapshot = terminal.terminal_snapshot_for_ui().expect("frame");
            assert_eq!(
                (
                    snapshot.cursor_row,
                    snapshot.cursor_column,
                    snapshot.cursor_visible
                ),
                (23, 2, true),
                "byte split {split}"
            );
        }
    }
}

#[tokio::test]
async fn queued_redraw_restores_cursor_before_publishing_without_a_time_delay() {
    for frame in [
        b"\x1b[?25l\x1b[22;13H23\x1b[24;3H\x1b[?25h".as_slice(),
        b"\x1b[?25l\x1b[22;13H23\x1b[?25h\x1b[24;3H".as_slice(),
    ] {
        for split in 0..=frame.len() {
            let mut state = test_state();
            let profile = SessionProfile::new_telnet("console", "127.0.0.1");
            let tab_id = state.open_terminal_tab(&profile);
            let terminal = state.terminal_mut(tab_id).expect("terminal");
            process_terminal_output(terminal, b"\x1b[24;3H").expect("initial cursor");
            assert!(terminal.prepare_terminal_output_snapshot());
            terminal.terminal_snapshot_for_ui().expect("initial frame");
            let mut presentation = TerminalPresentation::new();
            let (sender, mut receiver) = tokio::sync::mpsc::channel(2);
            sender.try_send(&frame[..split]).expect("first fragment");
            sender.try_send(&frame[split..]).expect("last fragment");
            while let Some(bytes) = presentation.try_recv_before_present(&mut receiver).await {
                let effects = process_terminal_output(terminal, bytes).expect("queued fragment");
                assert!(effects.presentation_hold.is_none());
                presentation.record_output(None, effects.presentation_hold);
            }
            assert!(terminal.prepare_terminal_output_snapshot());
            let snapshot = terminal
                .terminal_snapshot_for_ui()
                .expect("complete redraw");
            assert_eq!(
                (
                    snapshot.cursor_row,
                    snapshot.cursor_column,
                    snapshot.cursor_visible
                ),
                (23, 2, true),
                "byte split {split}"
            );
        }
    }
}

#[test]
fn cursor_visibility_remains_hidden_across_resize_and_disconnect() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    {
        let terminal = state.terminal_mut(tab_id).expect("terminal");
        terminal.connected = true;
        terminal.terminal_snapshot_for_ui().expect("initial frame");
        process_terminal_output(terminal, b"\x1b[?25l").expect("hide");
        assert!(terminal.prepare_terminal_output_snapshot());
    }
    assert!(state.resize_terminal(tab_id, 96, 30).expect("resize"));
    let terminal = state.terminal_mut(tab_id).expect("terminal");
    assert!(terminal.prepare_terminal_output_snapshot());
    let resized = terminal.terminal_snapshot_for_ui().expect("resized frame");
    assert!(!resized.cursor_visible);
    assert_eq!(resized.max_columns, 96);
    terminal.connected = false;
    assert!(
        !terminal
            .terminal_snapshot_for_ui()
            .expect("disconnected frame")
            .cursor_visible
    );
}

#[test]
fn synchronized_output_does_not_publish_an_initial_partial_frame() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    let terminal = state.terminal_mut(tab_id).expect("terminal should exist");

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[?2026hpartial");
    assert!(
        !terminal.prepare_terminal_output_snapshot(),
        "a synchronized first frame must not enter the UI queue"
    );
    assert!(
        terminal.terminal_snapshot_for_ui().is_none(),
        "no previous frame exists to present during the transaction"
    );

    terminal
        .terminal
        .as_mut()
        .expect("terminal model should exist")
        .process(b"\x1b[?2026l");
    assert!(terminal.prepare_terminal_output_snapshot());
    assert!(terminal.terminal_snapshot_for_ui().is_some());
}

#[test]
fn terminal_resize_discards_a_stale_pending_output_snapshot() {
    let mut state = test_state();
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    {
        let terminal = state.terminal_mut(tab_id).expect("terminal should exist");
        assert!(terminal.terminal_snapshot_for_ui().is_some());
        terminal
            .terminal
            .as_mut()
            .expect("terminal model should exist")
            .process(b"before resize");
        assert!(terminal.prepare_terminal_output_snapshot());
    }

    assert!(
        state
            .resize_terminal(tab_id, 96, 30)
            .expect("resize should work")
    );
    let snapshot = state
        .terminal_mut(tab_id)
        .expect("terminal should exist")
        .terminal_snapshot_for_ui()
        .expect("resized snapshot should be available");
    assert_eq!(snapshot.max_columns, 96);
    assert_eq!(snapshot.lines.len(), 30);
}

#[test]
fn osc52_settings_revocation_drops_application_confirmation() {
    let mut state = test_state();
    state.sessions.settings.terminal.osc52_clipboard = true;
    let profile = SessionProfile::new_telnet("console", "127.0.0.1");
    let tab_id = state.open_terminal_tab(&profile);
    state
        .terminal_mut(tab_id)
        .unwrap()
        .set_test_pending_clipboard_read(Arc::new(|text| text.to_owned()));
    state.sessions.settings.terminal.osc52_clipboard = false;
    state.apply_scrollback_setting();
    assert!(
        state
            .terminal(tab_id)
            .unwrap()
            .pending_clipboard_read
            .is_none()
    );
    state.sessions.settings.terminal.osc52_clipboard = true;
    state.apply_scrollback_setting();
    assert!(
        state
            .terminal(tab_id)
            .unwrap()
            .pending_clipboard_read
            .is_none()
    );
}

#[test]
fn sftp_pause_preserves_queue_phase_and_progress_races_for_both_directions() {
    for upload in [false, true] {
        let mut sftp = SftpBrowserState::default();
        let id = Uuid::new_v4();
        sftp.queue_transfer_event(id, "file.bin".into(), 100, upload, None, None)
            .expect("row");
        assert!(sftp.request_transfer_pause(id));
        sftp.apply_transfer_control(id, true, false);
        sftp.apply_transfer_control(id, false, false);
        assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
        assert!(sftp.request_transfer_pause(id));
        sftp.apply_transfer_control(id, true, false);
        sftp.start_transfer(id, "/file.bin".into(), "file.bin".into(), 100);
        sftp.update_transfer_progress(id, 25, 100);
        assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Paused);
        assert_eq!(sftp.transfers[0].downloaded_bytes, 25);
        assert_eq!(sftp.transfers[0].bytes_per_second, 0);
        sftp.apply_transfer_control(id, false, false);
        assert_eq!(
            sftp.transfers[0].phase,
            if upload {
                SftpTransferPhase::Uploading
            } else {
                SftpTransferPhase::Downloading
            }
        );
        assert_eq!(sftp.transfers[0].downloaded_bytes, 25);
    }
}

#[test]
fn sftp_inherited_pause_prevents_per_row_resume_and_new_tasks_inherit_page_pause() {
    let mut sftp = SftpBrowserState {
        transfers_paused: true,
        ..Default::default()
    };
    let id = Uuid::new_v4();
    sftp.queue_transfer(id, "file.bin".into(), 100)
        .expect("row");
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Paused);
    assert!(!sftp.transfer_is_resumable(id));
    assert!(!sftp.request_transfer_resume(id));
    assert!(sftp.transfer_is_cancellable(id));
    sftp.apply_transfer_control(id, false, false);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::Queued);
}

#[test]
fn sftp_transfer_conflict_arriving_during_resume_keeps_the_decision_visible() {
    let mut sftp = SftpBrowserState::default();
    let id = Uuid::new_v4();
    sftp.queue_upload_transfer(
        id,
        "file.bin".into(),
        10,
        std::env::temp_dir().join("file.bin"),
        "/file.bin".into(),
    )
    .expect("row");
    sftp.start_transfer(id, "/file.bin".into(), "file.bin".into(), 10);
    sftp.request_transfer_pause(id);
    sftp.apply_transfer_control(id, true, false);
    assert!(sftp.request_transfer_resume(id));
    sftp.record_transfer_conflict(PendingSftpConflict {
        upload: true,
        transfer_id: id,
        batch_id: Uuid::new_v4(),
        name: "file.bin".into(),
        target_size: Some(10),
        target_modified: Some(1),
    });
    sftp.apply_transfer_control(id, false, false);
    assert_eq!(sftp.transfers[0].phase, SftpTransferPhase::AwaitingConflict);
    assert_eq!(sftp.transfer_conflicts[0].transfer_id, id);
}
