use egui::accesskit::{Action, ActionRequest, NodeId, TreeId};

use super::*;

#[test]
fn dialog_typing_does_not_submit_and_run_and_cancel_each_send_once() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (intents, mut receiver) = mpsc::channel(4);
    let mut dialog = Dialog::default();
    let mut frame = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(520.0, 360.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                assert!(!dialog.show(
                    ui.ctx(),
                    7,
                    "fixture@example.invalid:22",
                    true,
                    &intents,
                    Color32::BLACK
                ));
            },
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    let button = |tree: egui::accesskit::TreeUpdate, label: &str| {
        tree.nodes
            .into_iter()
            .find_map(|(id, node)| {
                (node.role() == egui::accesskit::Role::Button && node.label() == Some(label))
                    .then_some((id, node.is_disabled()))
            })
            .unwrap()
    };
    let click = |target_node: NodeId| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_node,
            target_tree: TreeId::ROOT,
            data: None,
        })
    };
    // The modal sizing pass has no accessible children.
    frame(vec![]);
    let (_, disabled) = button(frame(vec![]), "Run");
    assert!(disabled);
    let (run, disabled) = button(
        frame(vec![egui::Event::Text("fixture-command".into())]),
        "Run",
    );
    assert!(!disabled);
    assert!(receiver.try_recv().is_err());
    frame(vec![click(run)]);
    let Intent::RemoteCommand(Request::Run { command, reply }) = receiver.try_recv().unwrap()
    else {
        panic!("Run should submit the command");
    };
    assert_eq!(command, "fixture-command");
    assert!(receiver.try_recv().is_err());

    let (cancel, disabled) = button(frame(vec![]), "Cancel command");
    assert!(!disabled);
    frame(vec![click(cancel)]);
    let Intent::RemoteCommand(Request::Cancel { reply: cancelled }) = receiver.try_recv().unwrap()
    else {
        panic!("Cancel should submit a cancellation");
    };
    cancelled.send(Ok(())).unwrap();
    let (_, disabled) = button(frame(vec![click(cancel)]), "Cancel command");
    assert!(disabled);
    assert!(receiver.try_recv().is_err());
    reply.send(Outcome::Cancelled).unwrap();
    frame(vec![]);
    assert_eq!(dialog.result, Some(Outcome::Cancelled));
}
