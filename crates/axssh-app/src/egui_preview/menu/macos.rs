//! AppKit menu bridge for the egui workspace. All AppKit objects stay on the UI thread.

use std::cell::Cell;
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

use super::{Availability, Command, Localizer, SECTIONS, commands};

struct MenuTargetState {
    sender: SyncSender<Command>,
    ctx: egui::Context,
    availability: Cell<Availability>,
}

define_class!(
    // SAFETY: The superclass is NSObject and both ivars are owned by the target.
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
            item_command(item).is_some_and(|command| self.ivars().availability.get().allows(command))
        }
    }

    impl MenuTarget {
        #[unsafe(method(activateAxsshEguiMenuItem:))]
        fn activate(&self, item: &NSMenuItem) {
            if let Some(command) = item_command(item)
                && self.ivars().availability.get().allows(command)
                && self.ivars().sender.try_send(command).is_ok()
            {
                self.ivars().ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        }
    }
);

fn item_command(item: &NSMenuItem) -> Option<Command> {
    commands().nth(usize::try_from(item.tag()).ok()?)
}

pub(super) struct NativeMenu {
    receiver: Receiver<Command>,
    target: Retained<MenuTarget>,
    items: Vec<MenuItem>,
    sections: Vec<(Retained<NSMenuItem>, Retained<NSMenu>)>,
}

struct MenuItem {
    command: Command,
    item: Retained<NSMenuItem>,
    shortcut: Cell<Option<KeyboardShortcut>>,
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

        let mut items = Vec::new();
        let mut sections = Vec::new();
        let mut index = 0;
        for (section, commands) in SECTIONS {
            let title = NSString::from_str(&locale.text(section));
            let top = NSMenuItem::new(mtm);
            top.setTitle(&title);
            let submenu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
            submenu.setAutoenablesItems(false);
            for &command in *commands {
                let tag = index;
                index += 1;
                let item = NSMenuItem::new(mtm);
                item.setTitle(&NSString::from_str(&locale.text(command.message())));
                item.setTag(tag);
                // SAFETY: This selector accepts the NSMenuItem sender. NativeMenu
                // retains the weakly referenced target for the workspace's lifetime.
                unsafe {
                    item.setTarget(Some(&target));
                    item.setAction(Some(sel!(activateAxsshEguiMenuItem:)));
                }
                if matches!(command, Command::Settings | Command::About) {
                    // Help is processed after File, so About lands above Settings.
                    application_menu.insertItem_atIndex(&item, 0);
                } else {
                    submenu.addItem(&item);
                }
                items.push(MenuItem {
                    command,
                    item,
                    shortcut: Cell::new(None),
                });
            }
            top.setSubmenu(Some(&submenu));
            menu_bar.addItem(&top);
            sections.push((top, submenu));
        }

        let native = Self {
            receiver,
            target,
            items,
            sections,
        };
        native.update(Availability::default(), settings);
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
    }

    pub(super) fn receive(&self) -> Option<Command> {
        self.receiver.try_recv().ok()
    }

    pub(super) fn update(&self, availability: Availability, settings: &ShortcutSettings) {
        self.target.ivars().availability.set(availability);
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
