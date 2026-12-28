use super::*;

#[test]
fn active_child_resolves_to_its_group_and_tab_order_follows_the_window() {
    let first = Uuid::from_u128(1);
    let root = Uuid::from_u128(2);
    let child = Uuid::from_u128(3);
    let window = WorkspaceWindowSnapshot {
        tab_ids: vec![first, child, root],
        active_tab_id: Some(child),
        panes: vec![PaneNodeSnapshot::Split {
            axis: "rows".into(),
            ratio_milli: 650,
            first: Box::new(PaneNodeSnapshot::Leaf(root)),
            second: Box::new(PaneNodeSnapshot::Leaf(child)),
        }],
        ..Default::default()
    };
    let plan = WindowTabs::new(&window, None);
    assert_eq!(plan.order, [first, root]);
    assert_eq!(plan.active, Some(root));
    assert_eq!(plan.focused, Some(child));
    assert_eq!(plan.in_launch_order().collect::<Vec<_>>(), [root, first]);
}

#[test]
fn terminal_snapshot_text_is_bounded_and_plain() {
    let text = format!(
        "{}\n\t\x1b[31m文字\r\u{009b}",
        "界".repeat(TERMINAL_TEXT_LIMIT)
    );
    let result = terminal_text(&text);
    assert!(result.len() <= TERMINAL_TEXT_LIMIT);
    assert!(result.starts_with('界'));
    assert!(result.ends_with("\n\t[31m文字"));
    assert!(!result.contains(['\x1b', '\r', '\u{009b}']));
}

#[tokio::test]
async fn checkpoint_uses_final_worker_text_and_leaves_slint_snapshot_intact() {
    let temp = tempfile::tempdir().unwrap();
    let compat = ConfigStore::new(temp.path().join("sessions.json"));
    let empty = WorkspaceSnapshot {
        version: WORKSPACE_SNAPSHOT_VERSION,
        ..Default::default()
    };
    compat.save_workspace(&empty).unwrap();
    let config = checkpoint_config(&compat);
    assert_eq!(
        load_startup_checkpoint(&compat, &config),
        Some(empty.clone())
    );
    let (checkpoint, writer) = Checkpoint::new(&Handle::current(), config.clone());
    let (text, history) = watch::channel(Arc::<str>::from("earlier"));
    let snapshot = WorkspaceSnapshot {
        tabs: vec![WorkspaceTabSnapshot {
            id: Uuid::new_v4(),
            title: "Terminal".into(),
            kind: "terminal".into(),
            ..Default::default()
        }],
        ..empty.clone()
    };
    checkpoint.sender.send_replace(Some(Capture {
        snapshot,
        histories: vec![(0, history)],
        sidebar: SidebarState::default(),
        shutting_down: true,
    }));
    drop(checkpoint);
    text.send_replace(Arc::from("final text"));
    drop(text);
    writer.await.unwrap().unwrap();
    let restored = load_checkpoint(&config).unwrap();
    assert_eq!(restored.tabs[0].terminal_text, "final text");
    assert_eq!(load_startup_checkpoint(&compat, &config), Some(restored));
    assert_eq!(load_checkpoint(&compat), Some(empty));
}

#[tokio::test]
async fn an_over_limit_layout_keeps_the_last_valid_checkpoint_and_saves_sidebar_state() {
    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let saved = WorkspaceSnapshot {
        version: WORKSPACE_SNAPSHOT_VERSION,
        ..Default::default()
    };
    config.save_workspace(&saved).unwrap();
    let (checkpoint, writer) = Checkpoint::new(&Handle::current(), config.clone());
    let snapshot = WorkspaceSnapshot {
        tabs: (0..257)
            .map(|_| WorkspaceTabSnapshot {
                id: Uuid::new_v4(),
                kind: "terminal".into(),
                ..Default::default()
            })
            .collect(),
        ..saved.clone()
    };
    let sidebar = SidebarState {
        compact: true,
        disclosure: axssh_config::config::SidebarDisclosure {
            collapsed_groups: ["Production".into()].into(),
            ..Default::default()
        },
    };
    checkpoint.sender.send_replace(Some(Capture {
        snapshot,
        histories: Vec::new(),
        sidebar: sidebar.clone(),
        shutting_down: true,
    }));
    drop(checkpoint);
    writer.await.unwrap().unwrap();
    assert_eq!(config.load_workspace().unwrap(), Some(saved));
    assert_eq!(load_sidebar_state(&config), sidebar);
}

#[tokio::test]
async fn idle_checkpoints_wait_for_text_but_pending_layouts_keep_sampling() {
    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let (mut checkpoint, writer) = Checkpoint::new(&Handle::current(), config);
    let start = checkpoint.last_write;
    assert_eq!(checkpoint.next_sample_delay(start), TEXT_INTERVAL);
    checkpoint.layout_pending = Some((start, start));
    assert_eq!(checkpoint.next_sample_delay(start), SAMPLE_INTERVAL);
    let remaining = Duration::from_millis(20);
    assert_eq!(
        checkpoint.next_sample_delay(start + TEXT_INTERVAL - remaining),
        remaining
    );
    drop(checkpoint);
    writer.await.unwrap().unwrap();
}
