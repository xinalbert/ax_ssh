use super::*;

#[test]
fn windows_path_presentation_keeps_canonical_identity_and_supports_remote_paste() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            use i_slint_core::accessibility::AccessibleStringProperty;
            use i_slint_core::item_tree::ItemRc;
            use i_slint_core::window::WindowInner;
            use std::cell::RefCell;
            use std::ops::ControlFlow;
            use std::rc::Rc;

            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            wire_menu_helpers(ui);
            ui.set_detached_window(detached);
            ui.set_active_tab_kind("sftp".into());
            ui.set_sftp_available(true);
            ui.set_sftp_open(true);
            ui.set_local_sftp_loaded(true);
            let navigated = Rc::new(RefCell::new(Vec::new()));
            let received = navigated.clone();
            ui.on_list_local_sftp_directory(move |path| received.borrow_mut().push(path));
            let remote_navigated = Rc::new(RefCell::new(Vec::new()));
            let received = remote_navigated.clone();
            ui.on_list_sftp_directory(move |path| received.borrow_mut().push(path));
            let copied = Rc::new(RefCell::new(Vec::new()));
            let received = copied.clone();
            ui.on_write_clipboard(move |path| received.borrow_mut().push(path));
            ui.show().expect("headless Windows path window");
            harness.window.set_size(slint::PhysicalSize::new(1800, 740));

            for (raw, readable, remote_raw, remote_readable) in [
                (
                    r"\\?\D:\software\Xming",
                    r"D:\software\Xming",
                    "/G:/albertxin/2026/mol_dock",
                    r"G:\albertxin\2026\mol_dock",
                ),
                (
                    r"\\?\UNC\server\share\研究",
                    r"\\server\share\研究",
                    "/c:/Program Files/研究 📁",
                    r"c:\Program Files\研究 📁",
                ),
            ] {
                ui.set_local_sftp_path(raw.into());
                ui.set_sftp_path(remote_raw.into());
                harness.settle();
                let local = ui.invoke_native_sftp_local_drop_region();
                let action = |label: &str, local_action: bool| {
                    ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            if item.is_visible()
                                && item
                                    .accessible_string_property(AccessibleStringProperty::Label)
                                    .as_deref()
                                    == Some(label)
                                && (item.map_to_window(item.geometry().origin).x >= local.x)
                                    == local_action
                            {
                                return ControlFlow::Break(item.clone());
                            }
                            ControlFlow::Continue(())
                        })
                        .expect("visible path action")
                };
                let click = |item: ItemRc| {
                    let point = item.map_to_window(item.geometry().center());
                    harness.click(slint::LogicalPosition::new(point.x, point.y));
                };
                for expected in [remote_readable, readable] {
                    let found = ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            if item.is_visible()
                                && let Some(text) =
                                    item.downcast::<i_slint_core::items::ComplexText>()
                                && i_slint_core::items::ComplexText::FIELD_OFFSETS
                                    .text()
                                    .apply_pin(text.as_pin_ref())
                                    .get()
                                    == expected
                            {
                                return ControlFlow::Break(());
                            }
                            ControlFlow::Continue(())
                        });
                    assert!(found.is_some(), "visible path must contain {expected:?}");
                }
                // Copy buttons and editor use the same complete readable path.
                click(action("Copy current path", true));
                assert_eq!(
                    copied.borrow().last().map(SharedString::as_str),
                    Some(readable)
                );
                click(action(&format!("Edit path: {readable}"), true));
                harness.press_key(slint::platform::Key::Return);
                assert_eq!(
                    navigated.borrow().last().map(SharedString::as_str),
                    Some(readable)
                );

                click(action("Path: Settings", true));
                harness.press_key(slint::platform::Key::DownArrow);
                harness.press_key(slint::platform::Key::Return);
                assert_eq!(
                    copied.borrow().last().map(SharedString::as_str),
                    Some(readable)
                );

                // Existing operational callbacks retain their canonical identity.
                click(action("Refresh", true));
                assert_eq!(
                    navigated.borrow().last().map(SharedString::as_str),
                    Some(raw)
                );
                assert_eq!(ui.get_local_sftp_path(), raw);
                click(action("Copy current path", false));
                assert_eq!(
                    copied.borrow().last().map(SharedString::as_str),
                    Some(remote_readable)
                );
                click(action(&format!("Edit path: {remote_readable}"), false));
                harness.press_key(slint::platform::Key::Return);
                assert_eq!(
                    remote_navigated.borrow().last().map(SharedString::as_str),
                    Some(remote_readable)
                );
                click(action("Path: Settings", false));
                harness.press_key(slint::platform::Key::DownArrow);
                harness.press_key(slint::platform::Key::Return);
                assert_eq!(
                    copied.borrow().last().map(SharedString::as_str),
                    Some(remote_readable)
                );

                // Exercise real clipboard paste into the complete path editor,
                // including Explorer's quoted "Copy as path" value.
                click(action(&format!("Edit path: {remote_readable}"), false));
                let pasted = r#""D:\Other folder\结果""#;
                harness.clipboard.borrow_mut()[0] = Some(pasted.to_owned());
                for text in ["a", "v"] {
                    use slint::platform::{Key, WindowEvent};
                    ui.window().dispatch_event(WindowEvent::KeyPressed {
                        text: Key::Control.into(),
                    });
                    ui.window()
                        .dispatch_event(WindowEvent::KeyPressed { text: text.into() });
                    ui.window()
                        .dispatch_event(WindowEvent::KeyReleased { text: text.into() });
                    ui.window().dispatch_event(WindowEvent::KeyReleased {
                        text: Key::Control.into(),
                    });
                }
                harness.press_key(slint::platform::Key::Return);
                assert_eq!(
                    remote_navigated.borrow().last().map(SharedString::as_str),
                    Some(pasted)
                );

                click(action("Refresh", false));
                assert_eq!(
                    remote_navigated.borrow().last().map(SharedString::as_str),
                    Some(remote_raw)
                );
                assert_eq!(ui.get_sftp_path(), remote_raw);
            }
            ui.hide().expect("headless Windows path window");
        })
        .join()
        .expect("Windows path display and intent assertions");
    }
}

#[test]
fn sftp_primary_actions_and_full_path_editor_keep_their_pointer_routes() {
    std::thread::spawn(|| {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        wire_menu_helpers(ui);
        ui.set_detached_window(true);
        ui.set_active_tab_kind("sftp".into());
        ui.set_sftp_available(true);
        ui.set_sftp_open(true);
        ui.set_local_sftp_loaded(true);
        ui.set_sftp_upload_ready(true);
        ui.set_local_sftp_upload_selection_ready(true);
        ui.set_sftp_selected_count(2);
        ui.set_local_sftp_selected_count(2);
        ui.set_sftp_path("/remote".into());
        let path = "/a/b/c/d/e/f/g/very-long-intermediate-directory/another-long-directory/final-artifacts/当前目录";
        ui.set_local_sftp_path(path.into());

        let downloads = Rc::new(Cell::new(0));
        let received_downloads = downloads.clone();
        ui.on_download_selected_remote_sftp(move || {
            received_downloads.set(received_downloads.get() + 1);
        });
        let uploads = Rc::new(Cell::new(0));
        let received_uploads = uploads.clone();
        ui.on_upload_selected_local_sftp(move || {
            received_uploads.set(received_uploads.get() + 1);
        });
        let paths = Rc::new(RefCell::new(Vec::new()));
        let received_paths = paths.clone();
        ui.on_list_local_sftp_directory(move |path| received_paths.borrow_mut().push(path));
        let copied = Rc::new(RefCell::new(Vec::new()));
        let received_copies = copied.clone();
        ui.on_write_clipboard(move |path| received_copies.borrow_mut().push(path));

        ui.show().expect("headless SFTP window should show");
        for width in [1180, 940] {
            harness
                .window
                .set_size(slint::PhysicalSize::new(width, 740));
            harness.settle();
            let local = ui.invoke_native_sftp_local_drop_region();
            let theme = ui.global::<Theme>();
            let title_y = local.y + theme.get_sftp_toolbar_height() / 2.0;
            harness.click(slint::LogicalPosition::new(
                local.x + local.width - theme.get_sftp_column_padding() - 24.0,
                title_y,
            ));
            harness.click(slint::LogicalPosition::new(local.x - 32.0, title_y));
        }
        assert_eq!(uploads.get(), 2, "local header must route upload intent");
        assert_eq!(
            downloads.get(),
            2,
            "remote header must route download intent"
        );

        let local = ui.invoke_native_sftp_local_drop_region();
        let theme = ui.global::<Theme>();
        // Click the path after the navigation buttons; editing must submit
        // the original string even when only its ends fit in the display.
        harness.click(slint::LogicalPosition::new(
            local.x
                + theme.get_sftp_column_padding()
                + 3.0 * (theme.get_sftp_nav_icon_button_width() + theme.get_space_xs())
                + 24.0,
            local.y
                + theme.get_sftp_toolbar_height()
                + theme.get_sftp_path_row_padding_y()
                + theme.get_sftp_control_min_height() / 2.0,
        ));
        harness.press_key(slint::platform::Key::Return);
        assert_eq!(paths.borrow().as_slice(), &[SharedString::from(path)]);

        // The gear menu's copy action also keeps the exact original path.
        harness.click(slint::LogicalPosition::new(
            local.x + local.width - theme.get_sftp_column_padding() - 16.0,
            local.y
                + theme.get_sftp_toolbar_height()
                + theme.get_sftp_path_row_padding_y()
                + theme.get_sftp_control_min_height() / 2.0,
        ));
        harness.press_key(slint::platform::Key::DownArrow);
        harness.press_key(slint::platform::Key::Return);
        assert_eq!(copied.borrow().as_slice(), &[SharedString::from(path)]);

        ui.set_sftp_selected_count(0);
        ui.set_local_sftp_upload_selection_ready(false);
        harness.settle();
        let title_y = local.y + theme.get_sftp_toolbar_height() / 2.0;
        harness.click(slint::LogicalPosition::new(local.x - 32.0, title_y));
        harness.click(slint::LogicalPosition::new(
            local.x + local.width - theme.get_sftp_column_padding() - 24.0,
            title_y,
        ));
        assert_eq!(downloads.get(), 2, "empty selection must disable download");
        assert_eq!(uploads.get(), 2, "unready selection must disable upload");
        ui.hide().expect("headless SFTP window should hide");
    })
    .join()
    .expect("SFTP pointer routes should pass");
}

#[test]
fn sftp_middle_elision_fits_real_font_width_and_restores_full_path_on_resize() {
    std::thread::spawn(|| {
        use slint::platform::WindowAdapter;
        use std::ops::ControlFlow;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        ui.set_detached_window(true);
        ui.set_active_tab_kind("sftp".into());
        ui.set_sftp_available(true);
        ui.set_sftp_open(true);
        ui.set_local_sftp_loaded(true);
        let path =
            "/root/共享数据/研究/working/directory/intermediate-folder/latest-artifacts/最新结果";
        ui.set_local_sftp_path(path.into());
        ui.show().expect("headless path window should show");

        let displayed_path = || {
            let window = i_slint_core::window::WindowInner::from_pub(ui.window());
            let root = i_slint_core::item_tree::ItemRc::new_root(window.component());
            root.visit_descendants(|item| {
                if !item.is_visible() {
                    return ControlFlow::Continue(());
                }
                if let Some(text) = item.downcast::<i_slint_core::items::ComplexText>() {
                    let value = i_slint_core::items::ComplexText::FIELD_OFFSETS
                        .text()
                        .apply_pin(text.as_pin_ref())
                        .get();
                    if value.starts_with('/') && value.ends_with("最新结果") {
                        let measured = harness.window.renderer().text_size(
                            text.as_pin_ref(),
                            item,
                            None,
                            i_slint_core::items::TextWrap::NoWrap,
                        );
                        return ControlFlow::Break((
                            value,
                            measured.width,
                            item.geometry().size.width,
                        ));
                    }
                }
                ControlFlow::Continue(())
            })
            .expect("visible path text must be present")
        };

        harness.window.set_size(slint::PhysicalSize::new(760, 740));
        harness.settle();
        let (shortened, measured, available) = displayed_path();
        assert!(shortened.contains('…'), "narrow path must elide the middle");
        assert!(
            measured <= available + 0.5,
            "display must fit actual font width"
        );
        let (head, tail) = shortened.split_once('…').expect("ellipsis");
        assert!(path.starts_with(head) && path.ends_with(tail));
        assert!(tail.chars().count() >= head.chars().count());
        let local = ui.invoke_native_sftp_local_drop_region();
        assert!(
            available > local.width * 0.5,
            "path must keep most of its row alongside navigation controls"
        );

        harness.window.set_size(slint::PhysicalSize::new(1800, 740));
        harness.settle();
        let (expanded, measured, available) = displayed_path();
        assert_eq!(expanded, path, "a fitting path must be shown in full");
        assert!(measured <= available + 0.5);
        ui.hide().expect("headless path window should hide");
    })
    .join()
    .expect("path fitting assertions should pass");
}

#[test]
fn sftp_new_folder_menu_routes_from_empty_and_populated_remote_lists() {
    std::thread::spawn(|| {
        use slint::platform::{PointerEventButton, WindowAdapter, WindowEvent};
        use std::{cell::RefCell, rc::Rc};

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        wire_menu_helpers(ui);
        ui.set_detached_window(true);
        ui.set_active_tab_kind("sftp".into());
        ui.set_sftp_available(true);
        ui.set_sftp_open(true);
        ui.set_sftp_path("/remote".into());
        ui.set_local_sftp_loaded(true);
        ui.set_local_sftp_path("/local".into());

        let requests = Rc::new(RefCell::new(Vec::new()));
        let captured = requests.clone();
        ui.on_new_remote_sftp_folder(move |path| captured.borrow_mut().push(path));
        ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();

        let local = ui.invoke_native_sftp_local_drop_region();
        let position = slint::LogicalPosition::new(local.x - 100.0, local.y + 200.0);
        let open_menu = || {
            let window = harness.window.window();
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Right,
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Right,
            });
            harness.settle();
        };
        open_menu();
        harness.press_key(slint::platform::Key::Return);
        assert_eq!(
            requests.borrow().as_slice(),
            &[SharedString::from("/remote")]
        );

        ui.set_sftp_entries(ModelRc::new(VecModel::from(vec![SftpEntryRow {
            path: "/remote/file".into(),
            name: "file".into(),
            kind: "file".into(),
            ..Default::default()
        }])));
        harness.settle();
        open_menu();
        harness.press_key(slint::platform::Key::Return);
        assert_eq!(requests.borrow().len(), 2);
        ui.hide().unwrap();
    })
    .join()
    .unwrap();
}
