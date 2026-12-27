//! AppKit menu bridge for the egui workspace. All AppKit objects stay on the UI thread.

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use anyhow::{Context, Result};
use axssh_config::config::ShortcutSettings;
use eframe::egui::{self, Key, KeyboardShortcut};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, sel};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSMenuItemValidation,
};
use objc2_foundation::NSString;

use super::{Availability, Command, Localizer, MenuAction, SECTIONS, commands};

const RECENT_PATH_TAG: isize = -1;

struct MenuTargetState {
    sender: SyncSender<MenuAction>,
    ctx: egui::Context,
    availability: Cell<Availability>,
}

define_class!(
    // SAFETY: The superclass is NSObject and the target owns its ivars.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AxsshEguiMenuTarget"]
    #[ivars = MenuTargetState]
    struct MenuTarget;

    // SAFETY: The target inherits NSObject's implementation.
    unsafe impl NSObjectProtocol for MenuTarget {}

    // SAFETY: AppKit calls validation on the main thread with a menu item.
    unsafe impl NSMenuItemValidation for MenuTarget {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            item.action() == Some(sel!(quitAxsshEgui:))
                || item_enabled(item, self.ivars().availability.get())
        }
    }

    impl MenuTarget {
        #[unsafe(method(quitAxsshEgui:))]
        fn quit(&self, _sender: &NSMenuItem) {
            // AppKit's terminate: can exit before eframe returns to the checkpoint writer.
            self.ivars()
                .ctx
                .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }

        #[unsafe(method(activateAxsshEguiMenuItem:))]
        fn activate(&self, item: &NSMenuItem) {
            if !item_enabled(item, self.ivars().availability.get()) {
                return;
            }
            let action = if item.tag() == RECENT_PATH_TAG {
                item.representedObject()
                    .and_then(|path| path.downcast::<NSString>().ok())
                    .map(|path| MenuAction::OpenRecent(path.to_string()))
            } else {
                item_command(item).map(MenuAction::Command)
            };
            if let Some(action) = action
                && self.ivars().sender.try_send(action).is_ok()
            {
                self.ivars().ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        }
    }
);

fn item_command(item: &NSMenuItem) -> Option<Command> {
    commands().nth(usize::try_from(item.tag()).ok()?)
}

fn item_enabled(item: &NSMenuItem, availability: Availability) -> bool {
    if item.tag() == RECENT_PATH_TAG {
        availability.allows(Command::WorkspaceRecent)
    } else {
        item_command(item).is_some_and(|command| availability.allows(command))
    }
}

pub(super) struct NativeMenu {
    receiver: Receiver<MenuAction>,
    target: Retained<MenuTarget>,
    items: Vec<MenuItem>,
    sections: Vec<(Retained<NSMenuItem>, Retained<NSMenu>)>,
    recent_menu: Retained<NSMenu>,
    recent_paths: RefCell<Vec<String>>,
}

struct MenuItem {
    command: Command,
    item: Retained<NSMenuItem>,
    shortcut: Cell<Option<KeyboardShortcut>>,
}

impl MenuItem {
    fn new(mtm: MainThreadMarker, command: Command, tag: isize, locale: &Localizer) -> Self {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(&locale.text(command.message())));
        item.setTag(tag);
        Self {
            command,
            item,
            shortcut: Cell::new(None),
        }
    }
}

fn set_target(item: &NSMenuItem, target: &MenuTarget) {
    // SAFETY: The selector accepts an NSMenuItem sender. NativeMenu retains the
    // target for the lifetime of the menu's callbacks.
    unsafe {
        item.setTarget(Some(target));
        item.setAction(Some(sel!(activateAxsshEguiMenuItem:)));
    }
}

impl NativeMenu {
    pub(super) fn install(
        ctx: &egui::Context,
        settings: &ShortcutSettings,
        locale: &Localizer,
    ) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("AppKit requires the main thread")?;
        let app = NSApplication::sharedApplication(mtm);
        let menu_bar = app.mainMenu().context("winit has no application menu")?;
        let application_menu = menu_bar
            .itemArray()
            .firstObject()
            .and_then(|item| item.submenu())
            .context("winit has no application submenu")?;
        for item in application_menu.itemArray().iter() {
            if item.action() == Some(sel!(orderFrontStandardAboutPanel:)) {
                application_menu.removeItem(&item);
                break;
            }
        }
        let (sender, receiver) = sync_channel(16);
        let target = MenuTarget::alloc(mtm).set_ivars(MenuTargetState {
            sender,
            ctx: ctx.clone(),
            availability: Cell::default(),
        });
        // SAFETY: The target's ivars are initialized above and NSObject supports init.
        let target: Retained<MenuTarget> = unsafe { objc2::msg_send![super(target), init] };
        if let Some(quit) = application_menu
            .itemArray()
            .iter()
            .find(|item| item.action() == Some(sel!(terminate:)))
        {
            // SAFETY: NativeMenu retains the target and quitAxsshEgui: accepts an NSMenuItem.
            unsafe {
                quit.setTarget(Some(&target));
                quit.setAction(Some(sel!(quitAxsshEgui:)));
            }
        }

        let mut items = Vec::new();
        let mut sections = Vec::new();
        let mut index = 0;
        let recent_title = NSString::from_str(&locale.text(Command::WorkspaceRecent.message()));
        let recent_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &recent_title);
        recent_menu.setAutoenablesItems(false);
        for (section, commands) in SECTIONS {
            let title = NSString::from_str(&locale.text(section));
            let top = NSMenuItem::new(mtm);
            top.setTitle(&title);
            let submenu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
            submenu.setAutoenablesItems(false);
            for &command in *commands {
                let entry = MenuItem::new(mtm, command, index, locale);
                index += 1;
                if command == Command::WorkspaceRecent {
                    entry.item.setSubmenu(Some(&recent_menu));
                } else {
                    set_target(&entry.item, &target);
                }
                if matches!(command, Command::Settings | Command::About) {
                    // Help is processed after Edit, so About lands above Settings.
                    application_menu.insertItem_atIndex(&entry.item, 0);
                } else {
                    submenu.addItem(&entry.item);
                }
                items.push(entry);
            }
            top.setSubmenu(Some(&submenu));
            menu_bar.addItem(&top);
            sections.push((top, submenu));
        }
        let clear = MenuItem::new(mtm, Command::WorkspaceClearRecent, index, locale);
        set_target(&clear.item, &target);
        recent_menu.addItem(&clear.item);
        items.push(clear);

        let native = Self {
            receiver,
            target,
            items,
            sections,
            recent_menu,
            recent_paths: RefCell::default(),
        };
        native.update(Availability::default(), settings, &[]);
        Ok(native)
    }

    pub(super) fn relabel(&self, locale: &Localizer) {
        for ((top, submenu), (section, _)) in self.sections.iter().zip(SECTIONS) {
            let title = NSString::from_str(&locale.text(section));
            top.setTitle(&title);
            submenu.setTitle(&title);
        }
        for item in &self.items {
            item.item
                .setTitle(&NSString::from_str(&locale.text(item.command.message())));
        }
        self.recent_menu.setTitle(&NSString::from_str(
            &locale.text(Command::WorkspaceRecent.message()),
        ));
    }

    pub(super) fn receive(&self) -> Option<MenuAction> {
        self.receiver.try_recv().ok()
    }

    pub(super) fn update(
        &self,
        availability: Availability,
        settings: &ShortcutSettings,
        recent: &[String],
    ) {
        self.target.ivars().availability.set(availability);
        self.update_recent(recent);
        for MenuItem {
            command,
            item,
            shortcut,
        } in &self.items
        {
            let enabled = availability.allows(*command);
            if enabled != item.isEnabled() {
                item.setEnabled(enabled);
            }
            let binding = availability.shortcut(*command, settings);
            if binding != shortcut.replace(binding) {
                if let Some((key, modifiers)) = binding.and_then(key_equivalent) {
                    item.setKeyEquivalent(&NSString::from_str(&key));
                    item.setKeyEquivalentModifierMask(modifiers);
                } else {
                    item.setKeyEquivalent(&NSString::from_str(""));
                }
            }
        }
    }

    fn update_recent(&self, recent: &[String]) {
        let mut previous = self.recent_paths.borrow_mut();
        if previous.as_slice() == recent {
            return;
        }
        for _ in 0..previous.len() + usize::from(!previous.is_empty()) {
            self.recent_menu.removeItemAtIndex(0);
        }
        let mtm = self.target.mtm();
        if !recent.is_empty() {
            self.recent_menu
                .insertItem_atIndex(&NSMenuItem::separatorItem(mtm), 0);
        }
        for path in recent.iter().rev() {
            let item = NSMenuItem::new(mtm);
            let title = NSString::from_str(path);
            item.setTitle(&title);
            item.setToolTip(Some(&title));
            item.setTag(RECENT_PATH_TAG);
            // SAFETY: AppKit retains this immutable NSString as the item's payload.
            unsafe { item.setRepresentedObject(Some(&title)) };
            set_target(&item, &self.target);
            self.recent_menu.insertItem_atIndex(&item, 0);
        }
        previous.clear();
        previous.extend_from_slice(recent);
    }
}

pub(super) fn key_equivalent(shortcut: KeyboardShortcut) -> Option<(String, NSEventModifierFlags)> {
    use NSEventModifierFlags as Flags;

    let key = match shortcut.logical_key {
        Key::Tab => "\t".into(),
        Key::Enter => "\r".into(),
        Key::Escape => "\u{001b}".into(),
        Key::Backspace => "\u{0008}".into(),
        Key::Space => " ".into(),
        key => {
            let name = key.symbol_or_name();
            if name.len() == 1 {
                name.to_ascii_lowercase()
            } else {
                let function = name.strip_prefix('F')?.parse::<u32>().ok()?;
                char::from_u32(objc2_app_kit::NSF1FunctionKey + function.checked_sub(1)?)?
                    .to_string()
            }
        }
    };
    let mods = shortcut.modifiers;
    let mut flags = Flags::empty();
    flags.set(Flags::Command, mods.command || mods.mac_cmd);
    flags.set(Flags::Control, mods.ctrl);
    flags.set(Flags::Option, mods.alt);
    flags.set(Flags::Shift, mods.shift);
    Some((key, flags))
}
