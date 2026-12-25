//! Settings workbench and its draft, scoped to the egui workspace.

use anyhow::{Context, Result};
use axssh_config::config::{AppSettings, ConfigStore, ThemePalette};
use eframe::egui::{self, Align, Layout, Ui, vec2};
use tokio::{runtime::Handle, sync::oneshot};

use super::i18n::Localizer;
use super::{Sidebar, TabView, Workspace, apply_theme, color, controls};
use controls::DialogAction;

mod about;
mod form;
mod icons;
mod persistence;
mod x11;

#[cfg(test)]
mod tests;

pub(super) use about::About;
pub(super) use icons::paint_gear;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) enum Page {
    #[default]
    General,
    Appearance,
    Terminal,
    X11,
    Sftp,
    Workspace,
    Shortcuts,
    About,
}

const PAGES: [Page; 8] = [
    Page::General,
    Page::Appearance,
    Page::Terminal,
    Page::X11,
    Page::Sftp,
    Page::Workspace,
    Page::Shortcuts,
    Page::About,
];

impl Page {
    fn message(self) -> &'static str {
        match self {
            Self::General => "settings-general",
            Self::Appearance => "settings-appearance",
            Self::Terminal => "settings-terminal",
            Self::X11 => "settings-x11",
            Self::Sftp => "settings-sftp",
            Self::Workspace => "settings-workspace",
            Self::Shortcuts => "settings-shortcuts",
            Self::About => "settings-about",
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum CloseTarget {
    Tab,
    Window,
}

pub(super) struct SettingsView {
    page: Page,
    search: String,
    focus_search: bool,
    original: AppSettings,
    draft: AppSettings,
    discovered_shells: Vec<String>,
    shell_scan: Option<oneshot::Receiver<Vec<String>>>,
    x11_discovery: x11::Discovery,
    pending: Option<oneshot::Receiver<Result<persistence::Saved>>>,
    save_requested: bool,
    error: Option<String>,
    discard: Option<CloseTarget>,
}

impl SettingsView {
    fn new(page: Page, current: &AppSettings, runtime: &Handle, ctx: &egui::Context) -> Self {
        let (send, receive) = oneshot::channel();
        let ctx = ctx.clone();
        runtime.spawn_blocking(move || {
            let shells = axssh_transport::local_shell::discover_shells();
            if send.send(shells).is_ok() {
                ctx.request_repaint();
            }
        });
        Self {
            page,
            search: String::new(),
            focus_search: true,
            original: current.clone(),
            draft: current.clone(),
            discovered_shells: Vec::new(),
            shell_scan: Some(receive),
            x11_discovery: x11::Discovery::default(),
            pending: None,
            save_requested: false,
            error: None,
            discard: None,
        }
    }

    fn set_page(&mut self, page: Page) {
        self.page = page;
        self.search.clear();
    }

    pub(super) fn request_focus(&mut self) {
        self.focus_search = true;
    }

    pub(super) fn request_close(&mut self, target: CloseTarget) -> bool {
        if self.pending.is_some() {
            return true;
        }
        if self.draft == self.original {
            return false;
        }
        self.discard = Some(target);
        true
    }

    pub(super) fn take_save_request(&mut self) -> bool {
        std::mem::take(&mut self.save_requested)
    }

    pub(super) fn save(&mut self, ctx: &egui::Context, config: &ConfigStore, runtime: &Handle) {
        if self.pending.is_some() || self.draft == self.original {
            return;
        }
        let original = self.original.clone();
        let draft = self.draft.clone();
        let config = config.clone();
        let ctx = ctx.clone();
        let (send, receive) = oneshot::channel();
        self.pending = Some(receive);
        self.error = None;
        runtime.spawn_blocking(move || {
            match send.send(persistence::save(&config, &original, draft)) {
                Ok(()) => ctx.request_repaint(),
                Err(Err(error)) => tracing::warn!(%error, "Settings save failed after close"),
                Err(Ok(_)) => {}
            }
        });
    }

    fn poll(&mut self) -> Option<persistence::Saved> {
        if let Some(scan) = &mut self.shell_scan {
            match scan.try_recv() {
                Ok(shells) => {
                    self.discovered_shells = shells;
                    self.shell_scan = None;
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => {
                    tracing::warn!("local shell discovery worker stopped");
                    self.shell_scan = None;
                }
            }
        }
        let saved = match self.pending.as_mut()?.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return None,
            Err(error) => Err(error).context("Settings save worker stopped"),
        };
        self.pending = None;
        match saved {
            Ok(saved) => {
                self.draft.clone_from(&saved.settings);
                self.original.clone_from(&saved.settings);
                Some(saved)
            }
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                None
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        palette: &ThemePalette,
        sidebar: &Sidebar,
        locale: &Localizer,
        can_save: bool,
        about: &mut About,
    ) -> Option<CloseTarget> {
        let nav_width = if ui.available_width() >= 580.0 {
            212.0
        } else {
            44.0
        };
        ui.push_id("settings", |ui| {
            egui::Panel::left("settings_categories")
                .exact_size(nav_width)
                .resizable(false)
                .frame(egui::Frame::new().fill(color(&palette.panel)))
                .show(ui, |ui| {
                    self.navigation(ui, palette, locale, nav_width > 44.0)
                });
            self.header(ui, palette, locale);
            if self.pending.is_some() || self.draft != self.original || self.error.is_some() {
                self.footer(ui, locale, can_save);
            }
            egui::ScrollArea::vertical()
                .id_salt(("fields", self.page, self.search.is_empty()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(24, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().clamp(1.0, 900.0));
                            ui.add_enabled_ui(self.pending.is_none(), |ui| {
                                form::show(self, ui, palette, sidebar, locale, about);
                            });
                        });
                });
        });
        self.confirm_discard(ui.ctx(), palette, locale)
    }

    fn navigation(
        &mut self,
        ui: &mut Ui,
        palette: &ThemePalette,
        locale: &Localizer,
        expanded: bool,
    ) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(if expanded { 10 } else { 4 }, 10))
            .show(ui, |ui| {
                egui::Panel::bottom("settings_about")
                    .exact_size(36.0)
                    .show_separator_line(true)
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        top: 4,
                        ..Default::default()
                    }))
                    .show(ui, |ui| {
                        self.nav_button(ui, palette, locale, Page::About, expanded)
                    });
                ui.add_space(5.0);
                if expanded {
                    ui.add(
                        egui::Label::new(bold(&locale.text("settings"), 18.0)).selectable(false),
                    );
                    ui.add_space(10.0);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for page in PAGES.into_iter().filter(|page| *page != Page::About) {
                            self.nav_button(ui, palette, locale, page, expanded);
                        }
                    });
            });
    }

    fn nav_button(
        &mut self,
        ui: &mut Ui,
        palette: &ThemePalette,
        locale: &Localizer,
        page: Page,
        expanded: bool,
    ) {
        let title = locale.text(page.message());
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 32.0), egui::Sense::click());
        let active = self.search.trim().is_empty() && self.page == page;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, &title)
        });
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if active || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 4, color(&palette.panel_alt));
        }
        let accent = color(&palette.accent);
        if active {
            let bar = egui::Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(2.0, 20.0));
            ui.painter().rect_filled(bar, 1, accent);
        }
        let center = egui::pos2(
            if expanded {
                rect.left() + 21.0
            } else {
                rect.center().x
            },
            rect.center().y,
        );
        icons::paint(
            ui.painter(),
            center,
            page,
            if active {
                accent
            } else {
                color(&palette.muted)
            },
        );
        let mut truncated = !expanded;
        if expanded {
            let left = center.x + 19.0;
            let mut job = egui::text::LayoutJob::simple_singleline(
                title.to_string(),
                egui::FontId::proportional(14.0),
                color(&palette.text),
            );
            job.wrap =
                egui::text::TextWrapping::truncate_at_width((rect.right() - left - 4.0).max(1.0));
            let galley = ui.painter().layout_job(job);
            truncated = galley.elided;
            ui.painter().galley(
                egui::pos2(left, center.y - galley.size().y * 0.5),
                galley,
                color(&palette.text),
            );
        }
        if truncated {
            response.clone().on_hover_text(title);
        }
        if response.clicked() {
            self.set_page(page);
        }
    }

    fn header(&mut self, ui: &mut Ui, palette: &ThemePalette, locale: &Localizer) {
        egui::Panel::top("settings_header")
            .exact_size(52.0)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 10)))
            .show(ui, |ui| {
                let width = ui.available_width().clamp(1.0, 900.0);
                let heading = if self.search.trim().is_empty() {
                    locale.text(self.page.message())
                } else {
                    locale.text("settings-search-results")
                };
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if width >= 290.0 {
                        let title_width = (width * 0.28).clamp(155.0, 176.0);
                        ui.add_sized(
                            [title_width, 32.0],
                            egui::Label::new(bold(&heading, 18.0))
                                .selectable(false)
                                .halign(Align::Min)
                                .truncate(),
                        );
                    }
                    let search_width =
                        (width - (ui.cursor().left() - ui.max_rect().left())).max(1.0);
                    let response = ui.add_sized(
                        [search_width, 32.0],
                        controls::text_input(&mut self.search)
                            .id_salt("search")
                            .hint_text(locale.text("settings-search"))
                            .background_color(color(&palette.panel_alt))
                            .char_limit(128),
                    );
                    if std::mem::take(&mut self.focus_search) {
                        response.request_focus();
                    }
                });
            });
    }

    fn footer(&mut self, ui: &mut Ui, locale: &Localizer, can_save: bool) {
        egui::Panel::bottom("settings_actions")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        locale.text("settings-save-failed"),
                    );
                    ui.label(error);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.pending.is_some() {
                        ui.label(locale.text("settings-saving"));
                        ui.spinner();
                    } else {
                        self.save_requested = controls::primary_button(
                            ui,
                            can_save && self.draft != self.original,
                            &locale.text("settings-save"),
                        )
                        .clicked();
                        if ui.button(locale.text("settings-revert")).clicked() {
                            self.draft.clone_from(&self.original);
                            self.error = None;
                        }
                    }
                });
            });
    }

    fn confirm_discard(
        &mut self,
        ctx: &egui::Context,
        palette: &ThemePalette,
        locale: &Localizer,
    ) -> Option<CloseTarget> {
        let target = self.discard?;
        let response = controls::dialog(
            ctx,
            egui::Id::new("discard_settings"),
            locale.text("settings-discard-title"),
            color(&palette.overlay),
            |ui| {
                ui.label(locale.text("settings-discard-help"));
                controls::dialog_actions_with_cancel(
                    ui,
                    &locale.text("settings-discard"),
                    true,
                    &locale.text("settings-cancel"),
                )
            },
        );
        if response.inner == Some(DialogAction::Confirm) {
            self.discard = None;
            self.draft.clone_from(&self.original);
            Some(target)
        } else {
            if response.inner == Some(DialogAction::Cancel) || response.should_close() {
                self.discard = None;
            }
            None
        }
    }
}

fn bold(text: &str, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .family(egui::FontFamily::Name("AxSSH bold".into()))
        .size(size)
}

impl Workspace {
    pub(super) fn open_settings(&mut self, ctx: &egui::Context, page: Page) {
        if let Some((id, view)) = self.settings_view_mut() {
            view.set_page(page);
            self.select(id);
        } else {
            let view = SettingsView::new(page, &self.settings, &self.runtime, ctx);
            self.add_tab(TabView::Settings(Box::new(view)), None, None);
            ctx.request_repaint();
        }
    }

    fn settings_view_mut(&mut self) -> Option<(u64, &mut SettingsView)> {
        self.views.iter_mut().find_map(|tab| {
            if let TabView::Settings(view) = &mut tab.view {
                Some((tab.id, view.as_mut()))
            } else {
                None
            }
        })
    }

    pub(super) fn settings_dialog_open(&self) -> bool {
        self.views
            .iter()
            .any(|tab| matches!(&tab.view, TabView::Settings(view) if view.discard.is_some()))
    }

    pub(super) fn settings_save_in_progress(&self) -> bool {
        self.views
            .iter()
            .any(|tab| matches!(&tab.view, TabView::Settings(view) if view.pending.is_some()))
    }

    pub(super) fn settings_have_unsaved_changes(&self) -> bool {
        self.views
            .iter()
            .any(|tab| matches!(&tab.view, TabView::Settings(view) if view.draft != view.original))
    }

    pub(super) fn poll_settings(&mut self, ctx: &egui::Context) {
        let runtime = self.runtime.clone();
        let Some((id, view)) = self.settings_view_mut() else {
            return;
        };
        if view.page == Page::X11 || !view.search.trim().is_empty() {
            view.x11_discovery.poll(&view.draft.x11, &runtime, ctx);
        }
        if ctx.input(|input| input.viewport().close_requested())
            && view.request_close(CloseTarget::Window)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if view.discard.is_some() {
                self.select(id);
            }
        }
        if let Some(saved) = self.settings_view_mut().and_then(|(_, view)| view.poll()) {
            if saved.settings.ui_language != self.settings.ui_language {
                let locale = saved
                    .settings
                    .ui_language
                    .resolved_locale(sys_locale::get_locale().as_deref());
                match Localizer::new(locale) {
                    Ok(locale) => {
                        self.locale = std::sync::Arc::new(locale);
                        self.locale.install(ctx);
                        self.menu.relabel(&self.locale);
                    }
                    Err(error) => {
                        tracing::error!(%error, "Cannot apply the saved interface language")
                    }
                }
            }
            if saved.settings.appearance.theme != self.settings.appearance.theme {
                apply_theme(ctx, &saved.settings);
            }
            if saved.settings.workspace.sidebar_width != self.settings.workspace.sidebar_width {
                self.sidebar
                    .set_width(ctx, saved.settings.workspace.sidebar_width);
            }
            if saved.settings.sftp_transfers.global_uploads
                != self.settings.sftp_transfers.global_uploads
            {
                axssh_transport::sftp::configure_global_upload_limit(usize::from(
                    saved.settings.sftp_transfers.global_uploads,
                ));
            }
            if saved.settings.sftp_transfer_filters != self.settings.sftp_transfer_filters {
                self.sftp_filters.send_replace(
                    saved
                        .settings
                        .sftp_transfer_filters
                        .effective_patterns()
                        .into(),
                );
            }
            if let Some(sidebar) = saved.sidebar {
                self.sidebar.replace_profiles(sidebar, ctx);
            }
            self.terminal_refresh.send_if_modified(|current| {
                let saved =
                    super::RefreshPolicy::new(&saved.settings.appearance, current.app_active);
                std::mem::replace(current, saved) != saved
            });
            self.settings = saved.settings;
        }
    }
}
