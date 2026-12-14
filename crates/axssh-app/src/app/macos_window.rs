//! Native macOS title-bar integration for the Slint window.

use anyhow::{Context, Result};
use ax_ssh::terminal::TerminalModifiers;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, NSObjectProtocol, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSButton, NSCellImagePosition, NSColor,
    NSDeleteFunctionKey, NSDownArrowFunctionKey, NSEndFunctionKey, NSEvent, NSEventModifierFlags,
    NSF1FunctionKey, NSHomeFunctionKey, NSImage, NSImageScaling, NSImageView, NSInsertFunctionKey,
    NSLeftArrowFunctionKey, NSMenu, NSMenuItem, NSPageDownFunctionKey, NSPageUpFunctionKey,
    NSRightArrowFunctionKey, NSUpArrowFunctionKey, NSView, NSWindow, NSWindowButton,
    NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{MainThreadMarker, NSData, NSObject, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::io::Cursor;

use super::input::NativeMenuShortcut;

thread_local! {
    // Slint creates the adapter synchronously while constructing the component;
    // Winit may only create its NSWindow later, when the event loop resumes.
    static MAIN_WINDOW_ATTRIBUTES_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Limit the main-window attributes to its first adapter, including failure
/// paths. Later detached windows and popups retain their native title bars.
pub(super) fn with_main_window_attributes<T>(create: impl FnOnce() -> T) -> T {
    struct ResetPending(bool);

    impl Drop for ResetPending {
        fn drop(&mut self) {
            MAIN_WINDOW_ATTRIBUTES_PENDING.set(self.0);
        }
    }

    let _reset = ResetPending(MAIN_WINDOW_ATTRIBUTES_PENDING.replace(true));
    create()
}

pub(super) fn window_attributes(
    attributes: slint::winit_030::winit::window::WindowAttributes,
) -> slint::winit_030::winit::window::WindowAttributes {
    use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;

    if MAIN_WINDOW_ATTRIBUTES_PENDING.replace(false) {
        attributes
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
    } else {
        attributes
    }
}

#[derive(Clone, Copy)]
pub(super) enum NativeMenuSection {
    Settings,
    About,
    RunRemoteCommand,
    PortForwarding,
    ForwardingManager,
}

struct NativeMenuTargetIvars {
    activate: Box<dyn Fn(NativeMenuSection)>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements. The target and its
    // callback are main-thread-only and are released with the Objective-C object.
    #[unsafe(super(NSObject))]
    #[name = "AxSSHNativeMenuTarget"]
    #[thread_kind = MainThreadOnly]
    #[ivars = NativeMenuTargetIvars]
    struct NativeMenuTarget;

    // SAFETY: NSObjectProtocol has no additional implementation requirements.
    unsafe impl NSObjectProtocol for NativeMenuTarget {}

    impl NativeMenuTarget {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)(NativeMenuSection::Settings);
        }

        #[unsafe(method(showAbout:))]
        fn show_about(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)(NativeMenuSection::About);
        }

        #[unsafe(method(runRemoteCommand:))]
        fn run_remote_command(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)(NativeMenuSection::RunRemoteCommand);
        }

        #[unsafe(method(portForwarding:))]
        fn port_forwarding(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)(NativeMenuSection::PortForwarding);
        }

        #[unsafe(method(forwardingManager:))]
        fn forwarding_manager(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)(NativeMenuSection::ForwardingManager);
        }
    }
);

impl NativeMenuTarget {
    fn new(
        mtm: MainThreadMarker,
        activate: impl Fn(NativeMenuSection) + 'static,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NativeMenuTargetIvars {
            activate: Box::new(activate),
        });
        // SAFETY: `this` is an allocated NativeMenuTarget and NSObject's `init`
        // has the selector signature used here.
        unsafe { msg_send![super(this), init] }
    }
}

const TITLE_BAR_BUTTON_TRAILING_MARGIN: f64 = 12.0;
// Place detached identity after the native traffic-light controls.
const TITLE_BAR_SYSTEM_ICON_LEADING_MARGIN: f64 = 80.0;
// Matches Theme.tab-platform-icon-size; the larger raster supports HiDPI.
const TITLE_BAR_SYSTEM_ICON_SIZE: f64 = 16.0;
const TITLE_BAR_SYSTEM_ICON_RASTER_SIZE: u32 = 64;

/// Resolved UI appearance only; the bridge supplies Theme's shared assets and
/// logical dimensions without exposing generated component types to AppKit.
pub(super) struct DetachedTitlebarStyle {
    pub(super) background: slint::Color,
    pub(super) icon_color: slint::Color,
    pub(super) button_size: f64,
    pub(super) button_spacing: f64,
    pub(super) split_icon_size: f64,
    pub(super) transfer_icon_size: f64,
    pub(super) split_right_icon: slint::Image,
    pub(super) split_down_icon: slint::Image,
    pub(super) return_icon: slint::Image,
}

extern "C-unwind" fn content_mouse_down_can_move_window(_view: &NSView, _cmd: Sel) -> Bool {
    // Slint owns every client-area pointer grab, including Tab reordering.
    // Rechecking currentEvent's position here can let AppKit take over a Tab
    // drag when the pointer crosses into a blank titlebar region. Slint's
    // actual blank-area TouchAreas explicitly request Winit's window drag;
    // native traffic-light controls remain AppKit-owned sibling views.
    Bool::NO
}

fn keep_tab_gestures_out_of_window_drag(view: &NSView) -> Result<()> {
    let original_class = view.class();
    let class_name = c"AxSSHInteractiveTitleBarContentView";
    let subclass = if let Some(subclass) = AnyClass::get(class_name) {
        if original_class == subclass {
            return Ok(());
        }
        anyhow::ensure!(
            subclass.superclass() == Some(original_class),
            "AppKit content view has an unexpected class"
        );
        subclass
    } else {
        let mut builder = ClassBuilder::new(class_name, original_class)
            .context("could not subclass the AppKit content view")?;
        // SAFETY: This method has NSView's no-argument BOOL getter signature.
        // The subclass adds no ivars and inherits Winit's input handlers.
        unsafe {
            builder.add_method(
                sel!(mouseDownCanMoveWindow),
                content_mouse_down_can_move_window as extern "C-unwind" fn(_, _) -> _,
            );
        }
        builder.register()
    };
    // SAFETY: The registered class directly subclasses the live view's class,
    // adds no ivars, and only overrides NSView's drag-region getter.
    let previous_class = unsafe { AnyObject::set_class(view, subclass) };
    debug_assert_eq!(previous_class, original_class);
    Ok(())
}

struct NativeTitleBarButtonIvars {
    activate: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSButton has no subclassing requirements. The callback is
    // main-thread-only and the title-bar view retains this button for its life.
    #[unsafe(super(NSButton))]
    #[name = "AxSSHNativeTitleBarButton"]
    #[thread_kind = MainThreadOnly]
    #[ivars = NativeTitleBarButtonIvars]
    struct NativeTitleBarButton;

    // SAFETY: NSObjectProtocol has no additional implementation requirements.
    unsafe impl NSObjectProtocol for NativeTitleBarButton {}

    impl NativeTitleBarButton {
        #[unsafe(method(activate:))]
        fn activate(&self, _sender: Option<&AnyObject>) {
            (self.ivars().activate)();
        }
    }
);

impl NativeTitleBarButton {
    fn new(mtm: MainThreadMarker, size: f64, activate: impl Fn() + 'static) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NativeTitleBarButtonIvars {
            activate: Box::new(activate),
        });
        // SAFETY: `this` is an allocated NativeTitleBarButton and NSButton's
        // initializer has the selector signature used here.
        unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(size, size),
            )]
        }
    }
}

struct NativeTitleBarSystemIconIvars {
    source: RefCell<Option<slint::Image>>,
}

define_class!(
    // SAFETY: NSImageView has no subclassing requirements. AppKit owns the
    // view and its single cached image for the lifetime of the native window.
    #[unsafe(super(NSImageView))]
    #[name = "AxSSHNativeTitleBarSystemIcon"]
    #[thread_kind = MainThreadOnly]
    #[ivars = NativeTitleBarSystemIconIvars]
    struct NativeTitleBarSystemIcon;

    // SAFETY: NSObjectProtocol has no additional implementation requirements.
    unsafe impl NSObjectProtocol for NativeTitleBarSystemIcon {}
);

impl NativeTitleBarSystemIcon {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NativeTitleBarSystemIconIvars {
            source: RefCell::new(None),
        });
        // SAFETY: `this` is allocated and NSImageView's frame initializer
        // accepts the NSRect value used here. The view stays main-thread-only.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

pub(super) fn configure(window: &slint::Window) -> Result<()> {
    with_native_view(window, |view| {
        let native_window = view.window().context("AppKit view has no NSWindow")?;
        native_window
            .setStyleMask(native_window.styleMask() | NSWindowStyleMask::FullSizeContentView);
        native_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        native_window.setTitlebarAppearsTransparent(true);
        native_window.setMovableByWindowBackground(false);
        keep_tab_gestures_out_of_window_drag(view)?;
        Ok(())
    })
}

pub(super) fn configure_detached_titlebar_buttons(
    window: &slint::Window,
    style: &DetachedTitlebarStyle,
    show_terminal_actions: bool,
    split_right: impl Fn() + 'static,
    split_down: impl Fn() + 'static,
    return_workspace: impl Fn() + 'static,
) -> Result<()> {
    let mtm =
        MainThreadMarker::new().context("macOS title-bar setup must run on the main thread")?;
    let mut buttons = Vec::with_capacity(if show_terminal_actions { 3 } else { 1 });
    if show_terminal_actions {
        buttons.push(configure_titlebar_button(
            mtm,
            style,
            &style.split_right_icon,
            style.split_icon_size,
            "Split active terminal vertically",
            split_right,
        )?);
        buttons.push(configure_titlebar_button(
            mtm,
            style,
            &style.split_down_icon,
            style.split_icon_size,
            "Split active terminal horizontally",
            split_down,
        )?);
    }
    let return_button = configure_titlebar_button(
        mtm,
        style,
        &style.return_icon,
        style.transfer_icon_size,
        "Return workspace to main window",
        return_workspace,
    )?;
    buttons.push(return_button);

    with_native_window(window, |native_window| {
        configure_detached_titlebar_appearance(native_window, style.background);
        let zoom_button = native_window
            .standardWindowButton(NSWindowButton::ZoomButton)
            .context("AppKit window has no standard zoom button")?;
        // SAFETY: AppKit owns the standard button and its superview for the
        // native window lifetime. The title-bar view retains added subviews.
        let title_bar = unsafe { zoom_button.superview() }
            .context("AppKit standard zoom button has no title-bar view")?;
        let bounds = title_bar.bounds();
        // Keep the shared width while fitting AppKit's native title-bar height.
        let button_height = style.button_size.min(bounds.size.height);
        let control_width = style.button_size * buttons.len() as f64
            + style.button_spacing * buttons.len().saturating_sub(1) as f64;
        let origin_x =
            (bounds.size.width - control_width - TITLE_BAR_BUTTON_TRAILING_MARGIN).max(0.0);
        let origin_y = ((bounds.size.height - button_height) / 2.0).max(0.0);
        for (index, button) in buttons.into_iter().enumerate() {
            let origin_x = origin_x + index as f64 * (style.button_size + style.button_spacing);
            button.setFrame(NSRect::new(
                NSPoint::new(origin_x, origin_y),
                NSSize::new(style.button_size, button_height),
            ));
            button.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);
            title_bar.addSubview(&button);
        }
        Ok(())
    })
}

pub(super) fn update_detached_titlebar_style(
    window: &slint::Window,
    style: &DetachedTitlebarStyle,
) -> Result<()> {
    with_native_window(window, |native_window| {
        configure_detached_titlebar_appearance(native_window, style.background);
        let zoom_button = native_window
            .standardWindowButton(NSWindowButton::ZoomButton)
            .context("AppKit window has no standard zoom button")?;
        // SAFETY: This live window owns its standard button and title-bar view.
        let title_bar = unsafe { zoom_button.superview() }
            .context("AppKit standard zoom button has no title-bar view")?;
        let tint = ns_color(style.icon_color);
        for view in title_bar.subviews().iter() {
            if let Ok(button) = view.downcast::<NativeTitleBarButton>() {
                button.setContentTintColor(Some(&tint));
            }
        }
        Ok(())
    })
}

fn configure_detached_titlebar_appearance(
    native_window: &NSWindow,
    terminal_background: slint::Color,
) {
    let titlebar_background = ns_color(terminal_background);
    native_window.setTitlebarAppearsTransparent(true);
    native_window.setBackgroundColor(Some(&titlebar_background));
}

pub(super) fn update_detached_system_icon(
    window: &slint::Window,
    source: &slint::Image,
    title: &str,
    release: &str,
    follow_theme: bool,
    text_color: slint::Color,
) -> Result<()> {
    let mtm =
        MainThreadMarker::new().context("macOS system icon must update on the main thread")?;
    with_native_window(window, |native_window| {
        let zoom_button = native_window
            .standardWindowButton(NSWindowButton::ZoomButton)
            .context("AppKit window has no standard zoom button")?;
        // SAFETY: The standard button and superview are borrowed only while
        // this live native window is held. AppKit retains the added image view.
        let title_bar = unsafe { zoom_button.superview() }
            .context("AppKit zoom button has no title-bar view")?;
        let icon = title_bar
            .subviews()
            .iter()
            .find_map(|view| view.downcast::<NativeTitleBarSystemIcon>().ok())
            .unwrap_or_else(|| {
                let icon = NativeTitleBarSystemIcon::new(mtm);
                icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
                icon.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMaxXMargin);
                title_bar.addSubview(&icon);
                icon
            });
        let bounds = title_bar.bounds();
        icon.setFrame(NSRect::new(
            NSPoint::new(
                TITLE_BAR_SYSTEM_ICON_LEADING_MARGIN,
                ((bounds.size.height - TITLE_BAR_SYSTEM_ICON_SIZE) / 2.0).max(0.0),
            ),
            NSSize::new(TITLE_BAR_SYSTEM_ICON_SIZE, TITLE_BAR_SYSTEM_ICON_SIZE),
        ));
        if icon.ivars().source.borrow().as_ref() != Some(source) {
            let data = NSData::with_bytes(&titlebar_icon_png(source)?);
            let image = NSImage::initWithData(NSImage::alloc(), &data)
                .context("AppKit could not decode the bundled system icon")?;
            icon.setImage(Some(&image));
            *icon.ivars().source.borrow_mut() = Some(source.clone());
        }
        let description = if release.is_empty() {
            title.to_owned()
        } else {
            format!("{title}\n{release}")
        };
        let label = NSString::from_str(&description);
        icon.setToolTip(Some(&label));
        if let Some(image) = icon.image() {
            image.setTemplate(follow_theme);
            image.setAccessibilityDescription(Some(&label));
        }
        let tint = follow_theme.then(|| ns_color(text_color));
        icon.setContentTintColor(tint.as_deref());
        Ok(())
    })
}

fn titlebar_icon_png(source: &slint::Image) -> Result<Vec<u8>> {
    let size = source.size();
    let longest = size.width.max(size.height);
    anyhow::ensure!(longest > 0, "system icon has no image pixels");
    let dimension = |value: u32| {
        ((u64::from(value) * u64::from(TITLE_BAR_SYSTEM_ICON_RASTER_SIZE)) / u64::from(longest))
            .max(1) as u32
    };
    let pixels = i_slint_core::graphics::image_to_rgba8_with_target_size(
        source,
        i_slint_core::graphics::IntSize::new(dimension(size.width), dimension(size.height)),
    )
    .context("bundled system icon has no readable pixel buffer")?;
    let rgba =
        ::image::RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.as_bytes().to_vec())
            .context("system icon pixel buffer has an invalid size")?;
    let thumbnail = ::image::DynamicImage::ImageRgba8(rgba).thumbnail(
        TITLE_BAR_SYSTEM_ICON_RASTER_SIZE,
        TITLE_BAR_SYSTEM_ICON_RASTER_SIZE,
    );
    let mut output = Cursor::new(Vec::new());
    thumbnail
        .write_to(&mut output, ::image::ImageFormat::Png)
        .context("cannot encode bounded title-bar system icon")?;
    Ok(output.into_inner())
}

fn ns_color(color: slint::Color) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(color.red()) / 255.0,
        f64::from(color.green()) / 255.0,
        f64::from(color.blue()) / 255.0,
        f64::from(color.alpha()) / 255.0,
    )
}

fn configure_titlebar_button(
    mtm: MainThreadMarker,
    style: &DetachedTitlebarStyle,
    source: &slint::Image,
    icon_size: f64,
    accessibility_description: &str,
    activate: impl Fn() + 'static,
) -> Result<Retained<NativeTitleBarButton>> {
    let button = NativeTitleBarButton::new(mtm, style.button_size, activate);
    let accessibility_description = NSString::from_str(accessibility_description);
    let data = NSData::with_bytes(&titlebar_icon_png(source)?);
    let image = NSImage::initWithData(NSImage::alloc(), &data)
        .context("AppKit could not decode the shared title-bar action icon")?;
    image.setSize(NSSize::new(icon_size, icon_size));
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(&accessibility_description));
    button.setTitle(&NSString::new());
    button.setImage(Some(&image));
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setImageScaling(NSImageScaling::ScaleNone);
    button.setBordered(false);
    button.setContentTintColor(Some(&ns_color(style.icon_color)));
    button.setToolTip(Some(&accessibility_description));
    // SAFETY: `activate:` is implemented by NativeTitleBarButton. NSControl
    // keeps targets weakly, while the title-bar view retains the button itself.
    unsafe {
        button.setTarget(Some(&button));
        button.setAction(Some(sel!(activate:)));
    }
    Ok(button)
}

pub(super) fn configure_application_icon() -> Result<()> {
    let mtm = MainThreadMarker::new().context("macOS icon setup must run on the main thread")?;
    let data = NSData::with_bytes(include_bytes!(concat!(
        env!("AXSSH_REPO_ROOT"),
        "/assets/ion/terminal_icon_all_formats/terminal_icon_256.png"
    )));
    let icon = NSImage::initWithData(NSImage::alloc(), &data)
        .context("macOS could not decode the bundled AxSSH icon")?;
    let application = NSApplication::sharedApplication(mtm);
    // SAFETY: `icon` is a valid NSImage retained for the duration of this call;
    // AppKit retains the image when it installs the application icon.
    unsafe { application.setApplicationIconImage(Some(&icon)) };
    Ok(())
}

/// Return AppKit's aggregate physical modifier state for the event currently
/// being dispatched. Slint intentionally swaps Command and Control on Apple
/// platforms, and its internal left/right state can miss a `flagsChanged`
/// event; AppKit remains the authoritative source for the current key chord.
pub(super) fn current_modifier_state() -> TerminalModifiers {
    let flags = NSEvent::modifierFlags_class();
    TerminalModifiers {
        alt: flags.contains(NSEventModifierFlags::Option),
        control: flags.contains(NSEventModifierFlags::Control),
        meta: flags.contains(NSEventModifierFlags::Command),
        shift: flags.contains(NSEventModifierFlags::Shift),
    }
}

/// Return the current cursor position in Slint's top-left logical coordinates.
///
/// AppKit reports a window-relative point in its bottom-left coordinate system.
/// The live Winit view converts that point into its own coordinates, which are
/// then normalized to the top-left convention used by Slint's SFTP geometry.
/// This must run synchronously on the UI thread while the window is alive.
pub(super) fn current_cursor_position(window: &slint::Window) -> Result<(f32, f32)> {
    with_native_view(window, |view| {
        let native_window = view.window().context("AppKit view has no NSWindow")?;
        let point =
            view.convertPoint_fromView(native_window.mouseLocationOutsideOfEventStream(), None);
        let bounds = view.bounds();
        let x = point.x - bounds.origin.x;
        let y = if view.isFlipped() {
            point.y - bounds.origin.y
        } else {
            bounds.size.height - (point.y - bounds.origin.y)
        };
        if !x.is_finite()
            || !y.is_finite()
            || x < f64::from(f32::MIN)
            || x > f64::from(f32::MAX)
            || y < f64::from(f32::MIN)
            || y > f64::from(f32::MAX)
        {
            anyhow::bail!("AppKit cursor position is not representable in Slint coordinates");
        }
        Ok((x as f32, y as f32))
    })
}

pub(super) fn configure_application_menu(
    shortcut: &NativeMenuShortcut,
    forwarding_shortcut: Option<&NativeMenuShortcut>,
    pane_title: &str,
    manager_title: &str,
    shortcut_enabled: bool,
    activate: impl Fn(NativeMenuSection) + 'static,
) -> Result<()> {
    let mtm = MainThreadMarker::new().context("macOS menu setup must run on the main thread")?;
    let application = NSApplication::sharedApplication(mtm);
    let main_menu = application
        .mainMenu()
        .context("AppKit application has no main menu")?;
    let application_menu = find_application_menu(&main_menu)?;
    let settings_title = NSString::from_str("Settings...");
    let settings_ellipsis_title = NSString::from_str("Settings…");
    let about_item = find_about_item(&application_menu);
    let target = NativeMenuTarget::new(mtm, activate);

    if let Some(about_item) = &about_item {
        bind_menu_item(about_item, &target, sel!(showAbout:));
    }

    let key_equivalent = NSString::from_str(&native_key_equivalent(&shortcut.key)?);
    let settings_item = match application_menu
        .itemWithTitle(&settings_title)
        .or_else(|| application_menu.itemWithTitle(&settings_ellipsis_title))
    {
        Some(item) => item,
        None => {
            // SAFETY: `openSettings:` is implemented by NativeMenuTarget with
            // the NSMenuItem action signature.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &settings_title,
                    Some(sel!(openSettings:)),
                    &key_equivalent,
                )
            };
            let insert_index = about_item
                .as_ref()
                .map(|item| application_menu.indexOfItem(item).saturating_add(1))
                .unwrap_or(0);
            application_menu.insertItem_atIndex(&item, insert_index);
            item
        }
    };
    settings_item.setKeyEquivalent(&key_equivalent);
    settings_item.setKeyEquivalentModifierMask(native_modifier_mask(shortcut.modifiers));
    settings_item.setEnabled(shortcut_enabled);
    bind_menu_item(&settings_item, &target, sel!(openSettings:));

    let pane_menu = find_menu_by_title(&main_menu, pane_title)
        .or_else(|| find_menu_by_title(&main_menu, "Pane"))
        .context("AppKit main menu has no Pane submenu")?;
    if let Some(legacy_pane_menu) = find_menu_by_title(&main_menu, "Pane") {
        let command_item = menu_item_or_insert(
            &legacy_pane_menu,
            "Run Remote Command",
            sel!(runRemoteCommand:),
            mtm,
        );
        command_item.setEnabled(shortcut_enabled);
        bind_menu_item(&command_item, &target, sel!(runRemoteCommand:));
        let forwarding_item = menu_item_or_insert(
            &legacy_pane_menu,
            "Port Forwarding",
            sel!(portForwarding:),
            mtm,
        );
        forwarding_item.setEnabled(shortcut_enabled);
        bind_menu_item(&forwarding_item, &target, sel!(portForwarding:));
    }
    let manager_item =
        menu_item_or_insert(&pane_menu, manager_title, sel!(forwardingManager:), mtm);
    if let Some(shortcut) = forwarding_shortcut {
        manager_item.setKeyEquivalent(&NSString::from_str(&native_key_equivalent(&shortcut.key)?));
        manager_item.setKeyEquivalentModifierMask(native_modifier_mask(shortcut.modifiers));
    } else {
        manager_item.setKeyEquivalent(&NSString::from_str(""));
    }
    manager_item.setEnabled(shortcut_enabled);
    bind_menu_item(&manager_item, &target, sel!(forwardingManager:));
    Ok(())
}

fn find_menu_by_title(main_menu: &NSMenu, title: &str) -> Option<Retained<NSMenu>> {
    let title = NSString::from_str(title);
    for index in 0..main_menu.numberOfItems().max(0) {
        if let Some(item) = main_menu.itemAtIndex(index)
            && let Some(submenu) = item.submenu()
            && (submenu.title().isEqualToString(&title) || item.title().isEqualToString(&title))
        {
            return Some(submenu);
        }
    }
    None
}

fn menu_item_or_insert(
    menu: &NSMenu,
    title: &str,
    action: Sel,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let title = NSString::from_str(title);
    if let Some(item) = menu.itemWithTitle(&title) {
        return item;
    }
    // SAFETY: action is implemented by NativeMenuTarget and the item is
    // retained by the AppKit submenu after insertion.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &title,
            Some(action),
            &NSString::from_str(""),
        )
    };
    menu.addItem(&item);
    item
}

fn find_application_menu(main_menu: &NSMenu) -> Result<Retained<NSMenu>> {
    let app_title = NSString::from_str("App");
    let mut named_submenu = None;
    let item_count = main_menu.numberOfItems().max(0);

    for index in 0..item_count {
        let Some(item) = main_menu.itemAtIndex(index) else {
            continue;
        };
        let Some(submenu) = item.submenu() else {
            continue;
        };
        if submenu.title().isEqualToString(&app_title) {
            named_submenu = Some(submenu.clone());
        }
        if find_about_item(&submenu).is_some() {
            return Ok(submenu);
        }
    }

    named_submenu.context("AppKit main menu has no application submenu")
}

fn find_about_item(menu: &NSMenu) -> Option<Retained<NSMenuItem>> {
    let item_count = menu.numberOfItems().max(0);
    for index in 0..item_count {
        let Some(item) = menu.itemAtIndex(index) else {
            continue;
        };
        if item.title().to_string().starts_with("About") {
            return Some(item);
        }
    }
    None
}

fn native_modifier_mask(modifiers: TerminalModifiers) -> NSEventModifierFlags {
    let mut mask = NSEventModifierFlags::empty();
    if modifiers.meta {
        mask |= NSEventModifierFlags::Command;
    }
    if modifiers.control {
        mask |= NSEventModifierFlags::Control;
    }
    if modifiers.alt {
        mask |= NSEventModifierFlags::Option;
    }
    if modifiers.shift {
        mask |= NSEventModifierFlags::Shift;
    }
    mask
}

fn native_key_equivalent(key: &str) -> Result<String> {
    let value = match key {
        "Backspace" => "\u{0008}".to_owned(),
        "Tab" | "Backtab" => "\t".to_owned(),
        "Enter" | "Return" => "\r".to_owned(),
        "Escape" => "\u{001b}".to_owned(),
        "Delete" => function_key(NSDeleteFunctionKey)?,
        "Space" => " ".to_owned(),
        "ArrowUp" | "UpArrow" => function_key(NSUpArrowFunctionKey)?,
        "ArrowDown" | "DownArrow" => function_key(NSDownArrowFunctionKey)?,
        "ArrowLeft" | "LeftArrow" => function_key(NSLeftArrowFunctionKey)?,
        "ArrowRight" | "RightArrow" => function_key(NSRightArrowFunctionKey)?,
        "Insert" => function_key(NSInsertFunctionKey)?,
        "Home" => function_key(NSHomeFunctionKey)?,
        "End" => function_key(NSEndFunctionKey)?,
        "PageUp" => function_key(NSPageUpFunctionKey)?,
        "PageDown" => function_key(NSPageDownFunctionKey)?,
        "Plus" => "+".to_owned(),
        "Comma" => ",".to_owned(),
        key if key
            .strip_prefix('F')
            .and_then(|number| number.parse::<u32>().ok())
            .is_some_and(|number| (1..=12).contains(&number)) =>
        {
            let number = key[1..]
                .parse::<u32>()
                .context("invalid function-key shortcut")?;
            function_key(NSF1FunctionKey + number - 1)?
        }
        key if key.chars().count() == 1 => key.to_lowercase(),
        _ => anyhow::bail!("unsupported macOS menu key"),
    };
    Ok(value)
}

fn function_key(code: u32) -> Result<String> {
    char::from_u32(code)
        .map(|key| key.to_string())
        .context("invalid AppKit function-key code")
}

fn with_native_window<T>(
    window: &slint::Window,
    operation: impl FnOnce(&NSWindow) -> Result<T>,
) -> Result<T> {
    with_native_view(window, |view| {
        let native_window = view.window().context("AppKit view has no NSWindow")?;
        operation(&native_window)
    })
}

/// Borrow Slint's live AppKit view for a synchronous main-thread operation.
///
/// The raw handle's lifetime is limited to this call, so callers must not
/// retain the borrowed view. Native child views may be retained by AppKit
/// only when they are explicitly removed by their owning operation.
pub(super) fn with_native_view<T>(
    window: &slint::Window,
    operation: impl FnOnce(&NSView) -> Result<T>,
) -> Result<T> {
    let handle = window.window_handle();
    let raw = handle
        .window_handle()
        .context("macOS window handle is not available")?
        .as_raw();
    let RawWindowHandle::AppKit(appkit) = raw else {
        anyhow::bail!("Slint did not create an AppKit window");
    };

    // SAFETY: raw-window-handle guarantees that `ns_view` points to the live
    // NSView owned by this window for the lifetime of the borrowed handle.
    let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    operation(view)
}

pub(super) fn is_key_window(window: &slint::Window) -> Result<bool> {
    with_native_window(window, |native_window| Ok(native_window.isKeyWindow()))
}

fn bind_menu_item(item: &NSMenuItem, target: &NativeMenuTarget, action: Sel) {
    // SAFETY: The selectors passed here are implemented by NativeMenuTarget.
    // NSMenuItem keeps a weak target, so representedObject retains the same
    // target for as long as the menu item remains installed.
    unsafe {
        item.setAction(Some(action));
        item.setTarget(Some(target));
        item.setRepresentedObject(Some(target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_titlebar_attributes_do_not_leak_to_detached_windows_or_popups() {
        use slint::winit_030::winit::window::WindowAttributes;

        let defaults = format!("{:?}", WindowAttributes::default());
        assert_eq!(
            format!("{:?}", window_attributes(WindowAttributes::default())),
            defaults
        );
        with_main_window_attributes(|| {
            let main = window_attributes(WindowAttributes::default().with_title("AxSSH"));
            assert_eq!(main.title, "AxSSH");
            assert!(
                main.decorations,
                "native traffic-light controls stay enabled"
            );
            let main = format!("{main:?}");
            for attribute in [
                "title_hidden: true",
                "titlebar_transparent: true",
                "fullsize_content_view: true",
                "titlebar_hidden: false",
                "titlebar_buttons_hidden: false",
            ] {
                assert!(main.contains(attribute), "missing {attribute}: {main}");
            }
            assert_eq!(
                format!("{:?}", window_attributes(WindowAttributes::default())),
                defaults
            );
        });
        assert_eq!(
            format!("{:?}", window_attributes(WindowAttributes::default())),
            defaults
        );
    }

    #[test]
    fn failed_main_construction_clears_unconsumed_titlebar_attributes() {
        use slint::winit_030::winit::window::WindowAttributes;

        let result: Result<()> = with_main_window_attributes(|| anyhow::bail!("creation failed"));
        assert!(result.is_err());
        assert_eq!(
            format!("{:?}", window_attributes(WindowAttributes::default())),
            format!("{:?}", WindowAttributes::default())
        );
    }

    #[test]
    fn retry_after_adapter_failure_receives_its_own_main_attributes() {
        use slint::winit_030::winit::window::WindowAttributes;

        let result: Result<()> = with_main_window_attributes(|| {
            let _ = window_attributes(WindowAttributes::default());
            anyhow::bail!("renderer creation failed")
        });
        assert!(result.is_err());
        let retry = with_main_window_attributes(|| window_attributes(WindowAttributes::default()));
        assert!(format!("{retry:?}").contains("fullsize_content_view: true"));
        assert_eq!(
            format!("{:?}", window_attributes(WindowAttributes::default())),
            format!("{:?}", WindowAttributes::default())
        );
    }

    #[test]
    fn detached_system_icon_png_preserves_alpha_color_and_bounds() {
        let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(256, 128);
        pixels
            .make_mut_slice()
            .fill(slint::Rgba8Pixel::new(32, 96, 160, 128));
        let source = slint::Image::from_rgba8(pixels);
        let encoded = titlebar_icon_png(&source).expect("title-bar icon should encode");
        let decoded = ::image::load_from_memory(&encoded)
            .expect("PNG should decode")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (64, 32));
        assert_eq!(decoded.get_pixel(32, 16).0, [32, 96, 160, 128]);
        assert!(encoded.len() < 64 * 64 * 4);
    }

    #[test]
    fn detached_system_icon_png_bounds_svg_and_rejects_empty_images() {
        let source = slint::Image::load_from_svg_data(
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="4096" height="1024"><rect width="4096" height="1024" fill="red"/></svg>"#,
        ).expect("SVG should load");
        let encoded = titlebar_icon_png(&source).expect("SVG should rasterize");
        let decoded = ::image::load_from_memory(&encoded)
            .expect("PNG should decode")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (64, 16));
        assert_eq!(decoded.get_pixel(32, 8).0, [255, 0, 0, 255]);
        assert!(titlebar_icon_png(&slint::Image::default()).is_err());
    }

    #[test]
    fn converts_settings_shortcut_keys_to_appkit_equivalents() {
        assert_eq!(native_key_equivalent(",").unwrap(), ",");
        assert_eq!(native_key_equivalent("Enter").unwrap(), "\r");
        assert_eq!(
            native_key_equivalent("ArrowUp").unwrap(),
            char::from_u32(NSUpArrowFunctionKey).unwrap().to_string()
        );
        assert_eq!(
            native_key_equivalent("F12").unwrap(),
            char::from_u32(NSF1FunctionKey + 11).unwrap().to_string()
        );
        assert!(native_key_equivalent("NotAKey").is_err());
    }

    #[test]
    fn converts_physical_modifiers_to_appkit_flags() {
        let mask = native_modifier_mask(TerminalModifiers {
            alt: true,
            control: true,
            meta: true,
            shift: true,
        });
        assert!(mask.contains(NSEventModifierFlags::Option));
        assert!(mask.contains(NSEventModifierFlags::Control));
        assert!(mask.contains(NSEventModifierFlags::Command));
        assert!(mask.contains(NSEventModifierFlags::Shift));
    }
}
