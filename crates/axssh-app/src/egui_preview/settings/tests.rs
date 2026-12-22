use super::*;
use axssh_config::config::SessionStore;
use egui::{Event, Pos2, RawInput, Rect};

fn labels(
    ctx: &egui::Context,
    view: &mut SettingsView,
    locale: &Localizer,
    width: f32,
    events: Vec<Event>,
) -> Vec<(String, Rect)> {
    let settings = &view.original;
    let palette = settings.appearance.theme.dark_palette();
    let sidebar = Sidebar::new(&SessionStore::default());
    let mut about = About::fixture(ctx);
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 530.0))),
            events,
            ..Default::default()
        },
        |ui| {
            view.show(ui, &palette, &sidebar, locale, true, &mut about);
        },
    );
    output.textures_delta.clear();
    output
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let label = node.label().or_else(|| node.value())?;
            let bounds = node.bounds()?;
            Some((
                label.to_owned(),
                Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
            ))
        })
        .collect()
}

#[tokio::test]
async fn settings_search_finds_other_pages_from_a_narrow_window() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let current = AppSettings::default();
    super::super::configure_style(&ctx, &current);
    let mut view = SettingsView::new(Page::General, &current, &Handle::current(), &ctx);
    let locale = Localizer::new("en").unwrap();
    let general = labels(&ctx, &mut view, &locale, 420.0, vec![]);
    assert!(
        general.iter().any(|(label, _)| label == "Language"),
        "{general:?}"
    );
    let about = general.iter().find(|(label, _)| label == "About").unwrap();
    assert!(about.1.top() > 475.0, "{about:?}");

    let found = labels(
        &ctx,
        &mut view,
        &locale,
        420.0,
        vec![Event::Text("sftp bandwidth".into())],
    );
    let (_, field) = found
        .iter()
        .find(|(label, _)| label == "Bandwidth limit (MiB/s)")
        .unwrap();
    assert!(field.left() >= 44.0 && field.right() <= 420.0, "{field:?}");
    assert!(!found.iter().any(|(label, _)| label == "Language"));
}

#[tokio::test]
async fn settings_search_follows_the_active_locale_and_keeps_english_aliases() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let current = AppSettings::default();
    super::super::configure_style(&ctx, &current);
    let mut view = SettingsView::new(Page::General, &current, &Handle::current(), &ctx);
    let locale = Localizer::new("en").unwrap();
    let _ = labels(&ctx, &mut view, &locale, 420.0, vec![]);
    let focus = ctx.memory(|memory| memory.focused());
    assert!(focus.is_some());
    let locale = Localizer::new("zh-CN").unwrap();

    let localized = labels(
        &ctx,
        &mut view,
        &locale,
        420.0,
        vec![Event::Text("带宽上限".into())],
    );
    let title = locale.text("settings-bandwidth-limit");
    assert!(localized.iter().any(|(label, _)| label == title.as_ref()));
    assert_eq!(ctx.memory(|memory| memory.focused()), focus);
    view.search = "sftp bandwidth".into();
    let english = labels(&ctx, &mut view, &locale, 420.0, vec![]);
    assert!(english.iter().any(|(label, _)| label == title.as_ref()));
}

#[tokio::test]
async fn closing_dirty_settings_requires_a_decision() {
    let ctx = egui::Context::default();
    let current = AppSettings::default();
    let mut view = SettingsView::new(Page::Workspace, &current, &Handle::current(), &ctx);
    assert!(!view.request_close(CloseTarget::Tab));
    view.draft.workspace.tab_width += 1;
    assert!(view.request_close(CloseTarget::Tab));
    assert!(view.discard == Some(CloseTarget::Tab));
    view.set_page(Page::Appearance);
    assert_ne!(view.original, view.draft);
}

#[tokio::test]
async fn about_copy_diagnostics_uses_public_build_metadata() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let current = AppSettings::default();
    super::super::configure_style(&ctx, &current);
    let mut view = SettingsView::new(Page::About, &current, &Handle::current(), &ctx);
    let locale = Localizer::new("en").unwrap();
    let palette = current.appearance.theme.dark_palette();
    let sidebar = Sidebar::new(&SessionStore::default());
    let mut about = About::fixture(&ctx);

    let mut render = |events| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 900.0))),
                events,
                ..Default::default()
            },
            |ui| {
                view.show(ui, &palette, &sidebar, &locale, true, &mut about);
            },
        );
        output.textures_delta.clear();
        output.platform_output
    };
    let update = render(vec![]).accesskit_update.unwrap();
    let matches =
        |node: &egui::accesskit::Node, text| node.label().or_else(|| node.value()) == Some(text);
    for expected in [
        "AxSSH",
        "2026.12.17",
        "abc123",
        "egui (eframe)",
        "GPL-3.0-only",
        "Open log folder",
        "Report a bug",
    ] {
        assert!(
            update.nodes.iter().any(|(_, node)| matches(node, expected)),
            "{expected}"
        );
    }
    let bounds = update
        .nodes
        .iter()
        .find_map(|(_, node)| {
            matches(node, "Copy diagnostics")
                .then(|| node.bounds())
                .flatten()
        })
        .unwrap();
    let pos = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    let click = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), click(true)]);
    let output = render(vec![click(false)]);
    let diagnostics = output
        .commands
        .iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .unwrap();
    assert_eq!(diagnostics.lines().count(), 7);
    assert!(diagnostics.contains("version: 2026.12.17\nbuild-revision: abc123\n"));
    assert!(diagnostics.ends_with("interface: egui\n"));
    assert!(!diagnostics.contains("private-runtime-logs"));
}
