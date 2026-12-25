use std::sync::Arc;

use axssh_config::config::SessionProfile;

use super::*;

#[test]
fn new_server_actions_fit_and_disable_connection_when_sessions_are_full() {
    use egui::accesskit::{Action, ActionRequest, TreeId};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::egui_preview::configure_style(&ctx, &Default::default());
    Arc::new(Localizer::new("fr").unwrap()).install(&ctx);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520.0, 360.0));
    let frame = |view: &ProfileTab, can_connect, events| {
        let mut action = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                action = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 8))
                    .show(ui, |ui| view.actions(ui, true, can_connect))
                    .inner;
            },
        );
        output.textures_delta.clear();
        (action, output.platform_output.accesskit_update.unwrap())
    };

    let new = ProfileTab::new(
        Target::New(String::new()),
        ProfileEditor::new(String::new()),
    );
    frame(&new, true, vec![]);
    let (_, tree) = frame(&new, true, vec![]);
    let button = |label| {
        tree.nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap()
    };
    let (cancel_id, cancel) = button("Annuler");
    let cancel = cancel.bounds().unwrap();
    let (connect_id, connect) = button("Enregistrer et connecter");
    assert!(!connect.is_disabled());
    let connect = connect.bounds().unwrap();
    let save = button("Enregistrer").1.bounds().unwrap();
    assert!((cancel.y0 - save.y0).abs() <= 1.0);
    assert!((connect.y0 - save.y0).abs() <= 1.0);
    assert!(f64::from(viewport.left()) < cancel.x0);
    assert!(cancel.x1 <= connect.x0 && connect.x1 <= save.x0);
    assert!(save.x1 < f64::from(viewport.right()));

    let click = |target_node| {
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })]
    };
    assert!(matches!(
        frame(&new, true, click(*connect_id)).0,
        Some(EditorAction::Confirm { connect: true })
    ));
    assert!(matches!(
        frame(&new, true, click(*cancel_id)).0,
        Some(EditorAction::Cancel)
    ));

    let (_, tree) = frame(&new, false, vec![]);
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.label() == Some("Enregistrer et connecter") && node.is_disabled()
    }));
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| { node.label() == Some("Enregistrer") && !node.is_disabled() })
    );

    let profile = SessionProfile::new("Database", "db.example.test", "alice");
    let edit = ProfileTab::new(Target::Edit(profile.id), ProfileEditor::edit(&profile));
    let (_, tree) = frame(&edit, true, vec![]);
    assert!(
        tree.nodes
            .iter()
            .all(|(_, node)| { node.label() != Some("Enregistrer et connecter") })
    );
}

#[tokio::test]
async fn edit_server_centers_the_form_and_keeps_controls_in_reach_when_resized() {
    use axssh_config::config::SessionStore;
    use egui::accesskit::{Action, ActionRequest, Node, Rect, Role, TreeId, TreeUpdate};

    fn label_bounds(tree: &TreeUpdate, name: &str) -> Rect {
        tree.nodes
            .iter()
            .find(|(_, node)| node.label() == Some(name))
            .and_then(|(_, node)| node.bounds())
            .unwrap()
    }

    fn input<'a>(tree: &'a TreeUpdate, value: &str) -> &'a Node {
        tree.nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextInput && node.value() == Some(value))
            .map(|(_, node)| node)
            .unwrap()
    }

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::egui_preview::configure_style(&ctx, &Default::default());
    Arc::new(Localizer::new("en").unwrap()).install(&ctx);
    ctx.global_style_mut(|style| style.animation_time = 0.0);
    let mut profile = SessionProfile::new("Database", "db.example.test", "alice");
    let ssh = profile.ssh_mut().unwrap();
    ssh.forward_agent = true;
    ssh.sftp_remote_path = "/reports".into();
    let mut tab = ProfileTab::new(Target::Edit(profile.id), ProfileEditor::edit(&profile));
    let sidebar = Sidebar::new(&SessionStore::default());
    let runtime = Handle::current();
    let mut frame = |width, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                assert!(
                    tab.show(
                        ui,
                        &sidebar,
                        &runtime,
                        EditorAvailability {
                            pending: false,
                            can_save: true,
                            can_connect: true
                        },
                        SftpTransferPolicy::normalized(2, 0),
                    )
                    .is_none()
                );
            },
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };

    frame(1200.0, vec![]);
    let wide = frame(1200.0, vec![]);
    let host = input(&wide, "db.example.test").bounds().unwrap();
    let port = input(&wide, "22").bounds().unwrap();
    let save = label_bounds(&wide, "Save");
    let sftp = label_bounds(&wide, "SFTP");
    assert!((host.y0 - port.y0).abs() <= 1.0, "{host:?}, {port:?}");
    assert!((70.0..=100.0).contains(&port.width()), "{port:?}");
    assert!(host.x1 < port.x0);
    assert!(
        (host.x0 + port.x1 - 1200.0).abs() < 20.0,
        "{host:?}, {port:?}"
    );
    assert!((save.x1 - port.x1).abs() <= 22.0);
    assert!(
        (0.0..55.0).contains(&(save.y0 - sftp.y1)),
        "{save:?}, {sftp:?}"
    );
    label_bounds(&wide, "Forward SSH agent");
    assert!(
        wide.nodes
            .iter()
            .all(|(_, node)| node.label() != Some("Remote default directory"))
    );
    let name_id = wide
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::TextInput && node.value() == Some("Database"))
        .unwrap()
        .0;
    assert_eq!(wide.focus, name_id, "Name should keep initial focus");

    frame(395.0, vec![]);
    let narrow = frame(395.0, vec![]);
    let host = input(&narrow, "db.example.test").bounds().unwrap();
    let port = input(&narrow, "22").bounds().unwrap();
    assert!(
        (host.x0 - port.x0).abs() <= 1.0 && host.y1 < port.y0,
        "{host:?}, {port:?}"
    );
    assert!((70.0..=100.0).contains(&port.width()));
    assert!(label_bounds(&narrow, "Save").x1 < 395.0);
    assert_eq!(narrow.focus, name_id, "Resizing should keep keyboard focus");

    let sftp = narrow
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("SFTP"))
        .unwrap()
        .0;
    frame(
        395.0,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: sftp,
            data: None,
        })],
    );
    let expanded = frame(395.0, vec![]);
    let remote = input(&expanded, "/reports").bounds().unwrap();
    assert!(label_bounds(&expanded, "SFTP").y1 < remote.y0);
}
