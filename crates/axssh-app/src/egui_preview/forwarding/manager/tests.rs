use std::sync::Arc;

use axssh_config::config::SessionStore;
use egui::accesskit::{Action, ActionRequest, Node, NodeId, Role, Toggled, TreeId, TreeUpdate};
use tokio::sync::mpsc;

use super::*;
use crate::egui_preview::session::Intent;

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::egui_preview::configure_style(&ctx, &Default::default());
    Arc::new(Localizer::new("en").unwrap()).install(&ctx);
    ctx
}

fn render(
    ctx: &egui::Context,
    manager: &mut Manager,
    sidebar: &Sidebar,
    targets: &[Target],
    width: f32,
    events: Vec<egui::Event>,
) -> TreeUpdate {
    render_frame(ctx, manager, sidebar, targets, width, events)
        .platform_output
        .accesskit_update
        .unwrap()
}

fn render_frame(
    ctx: &egui::Context,
    manager: &mut Manager,
    sidebar: &Sidebar,
    targets: &[Target],
    width: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 650.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            assert!(
                manager
                    .show(ui, sidebar, targets, &ThemePalette::default(), true)
                    .is_none()
            )
        },
    );
    output.textures_delta.clear();
    output
}

fn node<'a>(tree: &'a TreeUpdate, role: Role, name: &str) -> (NodeId, &'a Node) {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.role() == role && (node.value() == Some(name) || node.label() == Some(name))
        })
        .map(|(id, node)| (*id, node))
        .unwrap_or_else(|| panic!("missing {role:?} {name}"))
}

#[test]
fn empty_manager_centers_the_controls_and_stacks_them_in_a_narrow_window() {
    let ctx = context();
    let mut manager = Manager::default();
    let sidebar = Sidebar::new(&SessionStore {
        sessions: vec![SessionProfile::new("Database", "db.example.test", "alice")],
        ..SessionStore::default()
    });
    render(&ctx, &mut manager, &sidebar, &[], 1200.0, vec![]);
    let wide = render(&ctx, &mut manager, &sidebar, &[], 1200.0, vec![]);
    let server_node = node(&wide, Role::ComboBox, "Database").1;
    let session_node = node(&wide, Role::ComboBox, "No connected SSH session").1;
    assert!(session_node.is_disabled());
    assert_eq!(
        server_node.labelled_by(),
        &[node(&wide, Role::Label, "Saved server").0]
    );
    assert_eq!(
        session_node.labelled_by(),
        &[node(&wide, Role::Label, "SSH session").0]
    );
    let server = server_node.bounds().unwrap();
    let session = session_node.bounds().unwrap();
    assert!((server.y0 - session.y0).abs() < 1.0);
    assert!(server.x1 < session.x0);
    assert!(
        (server.x0 + session.x1 - 1200.0).abs() < 20.0,
        "{server:?}, {session:?}"
    );
    let new_rule = node(&wide, Role::Button, "New Rule").1.bounds().unwrap();
    let empty = node(&wide, Role::Label, "No forwarding rules for this server.")
        .1
        .bounds()
        .unwrap();
    assert!(session.y1 < new_rule.y0 && new_rule.y1 < empty.y0 && empty.y1 < 300.0);

    render(&ctx, &mut manager, &sidebar, &[], 395.0, vec![]);
    let narrow = render(&ctx, &mut manager, &sidebar, &[], 395.0, vec![]);
    let server = node(&narrow, Role::ComboBox, "Database")
        .1
        .bounds()
        .unwrap();
    let session = node(&narrow, Role::ComboBox, "No connected SSH session")
        .1
        .bounds()
        .unwrap();
    assert!((server.x0 - session.x0).abs() < 1.0 && server.y1 < session.y0);
    assert!(session.x1 < 395.0);
    assert!(!node(&narrow, Role::Button, "New Rule").1.is_disabled());
}

#[test]
fn saved_server_picker_shows_the_same_system_icon_in_the_field_and_menu() {
    let ctx = context();
    let mut manager = Manager::default();
    let mut database = SessionProfile::new("Database", "db.example.test", "alice");
    database.system_icon_override = Some("ubuntu".into());
    let gateway = SessionProfile::new("Gateway", "gateway.example.test", "alice");
    let gateway_id = gateway.id;
    let mut sidebar = Sidebar::new(&SessionStore {
        sessions: vec![
            database,
            gateway,
            SessionProfile::new_telnet("Telnet only", "telnet.example.test"),
        ],
        ..SessionStore::default()
    });
    sidebar.load_icons();
    sidebar.upload_icons(&ctx);
    let icon = ctx
        .tex_manager()
        .read()
        .allocated()
        .find_map(|(id, meta)| (meta.name == "sidebar-system-icon-ubuntu").then_some(*id))
        .unwrap();
    let frame = render_frame(&ctx, &mut manager, &sidebar, &[], 395.0, vec![]);
    let tree = frame.platform_output.accesskit_update.as_ref().unwrap();
    let (picker, _) = node(tree, Role::ComboBox, "Database");
    let count_icons =
        |frame: &egui::FullOutput| {
            frame.shapes.iter().filter(|shape| {
            matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == icon)
        }).count()
        };
    assert_eq!(count_icons(&frame), 1);

    let click = |target_node| {
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })]
    };
    render_frame(&ctx, &mut manager, &sidebar, &[], 395.0, click(picker));
    let menu = render_frame(&ctx, &mut manager, &sidebar, &[], 395.0, vec![]);
    assert_eq!(count_icons(&menu), 2);
    let tree = menu.platform_output.accesskit_update.as_ref().unwrap();
    assert_eq!(
        node(tree, Role::Button, "Database").1.toggled(),
        Some(Toggled::True)
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Telnet only"))
    );
    let (gateway_row, _) = node(tree, Role::Button, "Gateway");
    render_frame(&ctx, &mut manager, &sidebar, &[], 395.0, click(gateway_row));
    let changed = render_frame(&ctx, &mut manager, &sidebar, &[], 395.0, vec![]);
    assert_eq!(manager.profile, Some(gateway_id));
    assert_eq!(count_icons(&changed), 0);
    node(
        changed.platform_output.accesskit_update.as_ref().unwrap(),
        Role::ComboBox,
        "Gateway",
    );
}

#[test]
fn manual_rule_starts_on_the_selected_session_for_the_saved_server() {
    let ctx = context();
    let mut manager = Manager::default();
    let mut profile = SessionProfile::new("Database", "db.example.test", "alice");
    let mut preset =
        ForwardingPreset::new(ForwardingPresetMode::Local, "8000", "localhost:8001").unwrap();
    preset.enabled = false;
    profile.ssh_mut().unwrap().forwarding_history.push(preset);
    let profile_id = profile.id;
    let sidebar = Sidebar::new(&SessionStore {
        sessions: vec![profile],
        ..SessionStore::default()
    });
    let (other, mut other_requests) = mpsc::channel(1);
    let (connection, mut requests) = mpsc::channel(1);
    let targets = [
        Target {
            pane: 1,
            profile: Uuid::new_v4(),
            title: "Other server".into(),
            connection: other,
        },
        Target {
            pane: 2,
            profile: profile_id,
            title: "Database terminal".into(),
            connection,
        },
    ];
    manager.pane = Some(1);
    let tree = render(&ctx, &mut manager, &sidebar, &targets, 395.0, vec![]);
    assert!(
        !node(&tree, Role::ComboBox, "Database terminal")
            .1
            .is_disabled()
    );
    node(&tree, Role::Label, "Start manually");
    let (start, _) = node(&tree, Role::Button, "Start");
    assert!(requests.try_recv().is_err());

    render(
        &ctx,
        &mut manager,
        &sidebar,
        &targets,
        395.0,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: start,
            data: None,
        })],
    );
    assert!(matches!(
        requests.try_recv(),
        Ok(Intent::Forwarding(Request::Start(_), _))
    ));
    assert!(other_requests.try_recv().is_err());
}
