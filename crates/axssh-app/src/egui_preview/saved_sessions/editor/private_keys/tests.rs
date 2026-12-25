use egui::accesskit::{Action, ActionRequest, NodeId, TreeId};

use super::*;

#[tokio::test]
async fn local_key_list_only_updates_the_path_after_selection() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = Localizer::new("en").unwrap();
    let (send, receive) = oneshot::channel();
    let mut options = Options::Loading(receive);
    let candidate = "/fixture/.ssh/id_ed25519";
    let mut selected = "/fixture/manual_key".to_owned();
    let runtime = Handle::current();
    let frame = |options: &mut Options, selected: &mut String, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| options.show(ui, &locale, &runtime, selected),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    let click = |target_node: NodeId| {
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })]
    };
    assert!(send.send(Ok(vec![candidate.to_owned()])).is_ok());
    frame(&mut options, &mut selected, vec![]);
    let tree = frame(&mut options, &mut selected, vec![]);
    let picker = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            node.value() == Some("Choose a key") || node.label() == Some("Choose a key")
        })
        .unwrap()
        .0;
    assert_eq!(selected, "/fixture/manual_key");

    frame(&mut options, &mut selected, click(picker));
    let tree = frame(&mut options, &mut selected, vec![]);
    let item = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some(candidate))
        .unwrap()
        .0;
    frame(&mut options, &mut selected, click(item));
    assert_eq!(selected, candidate);
    let closed = frame(&mut options, &mut selected, vec![]);
    assert!(
        closed.nodes.iter().all(|(_, node)| {
            node.label() != Some(candidate) && node.value() != Some(candidate)
        })
    );
}
