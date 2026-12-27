use axssh_config::config::{
    MAX_HOST_CHARS, MAX_PRIVATE_KEY_PATH_CHARS, MAX_SESSION_NAME_CHARS, MAX_SFTP_PER_TAB_TRANSFERS,
    MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND, MAX_USERNAME_CHARS, MIN_SFTP_PER_TAB_TRANSFERS,
    SessionProtocol, SftpTransferPolicy, X11ForwardingMode,
};
use eframe::egui::{self, Align, Layout, RichText, Ui, UiBuilder};
use tokio::runtime::Handle;
use zeroize::Zeroizing;

use crate::egui_preview::i18n::Localizer;

use super::{
    Auth, DirectEditor, ProfileEditor, SftpEditor, Sidebar, SshEditor, controls, direct, field,
};

impl ProfileEditor {
    pub(in crate::egui_preview::saved_sessions) fn fields(
        &mut self,
        ui: &mut Ui,
        sidebar: &Sidebar,
        focus_name: bool,
        default_limits: SftpTransferPolicy,
        runtime: &Handle,
    ) -> bool {
        let locale = Localizer::current(ui.ctx());
        let discover = section(ui, "connection", |ui| {
            heading(ui, &locale.text("saved-connection"));
            pair(
                ui,
                "name-and-group",
                240.0,
                |ui| {
                    let name = field(
                        ui,
                        &locale.text("file-name"),
                        &mut self.name,
                        MAX_SESSION_NAME_CHARS,
                    );
                    if focus_name {
                        name.request_focus();
                    }
                },
                |ui| {
                    let label = ui.label(locale.text("saved-group"));
                    let selected = if self.group.is_empty() {
                        locale.text("sidebar-ungrouped")
                    } else {
                        self.group.as_str().into()
                    };
                    egui::ComboBox::from_id_salt("server-group")
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.group,
                                String::new(),
                                locale.text("sidebar-ungrouped"),
                            );
                            for name in sidebar.named_groups() {
                                ui.selectable_value(&mut self.group, name.to_owned(), name);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                },
            );
            if self.expected.is_none() {
                self.protocol_choice(ui, &locale);
            }
            if let Some(direct) = &mut self.direct {
                return direct.fields(ui, &locale);
            }
            if let Some(ssh) = &mut self.ssh {
                let endpoint_changed = endpoint(ui, &locale, &mut ssh.host, &mut ssh.port);
                if endpoint_changed {
                    ssh.forward_agent = false;
                    ssh.password = Zeroizing::default();
                    ssh.host_key.clear();
                    ssh.host_key_edited = false;
                }
            }
            false
        });
        if self.protocol == SessionProtocol::Ssh
            && let Some(ssh) = &mut self.ssh
        {
            section(ui, "authentication", |ui| {
                ssh.authentication(ui, &locale, runtime)
            });
            section(ui, "ssh-options", |ui| {
                let configured = !ssh.host_key.is_empty()
                    || ssh.forward_agent
                    || ssh.x11_forwarding != X11ForwardingMode::default();
                disclosure(ui, "saved-ssh-options", &locale, configured, |ui| {
                    ssh.options(ui, &locale);
                });
            });
            section(ui, "sftp", |ui| {
                disclosure(ui, "settings-sftp", &locale, false, |ui| {
                    ssh.sftp.fields(ui, &locale, default_limits);
                });
            });
        }
        discover
    }

    fn protocol_choice(&mut self, ui: &mut Ui, locale: &Localizer) {
        let previous = self.protocol;
        let label = ui.label(locale.text("saved-protocol"));
        egui::ComboBox::from_id_salt("server-protocol")
            .selected_text(direct::protocol_label(locale, self.protocol))
            .show_ui(ui, |ui| {
                for protocol in [
                    SessionProtocol::Ssh,
                    SessionProtocol::Telnet,
                    SessionProtocol::Serial,
                ] {
                    ui.selectable_value(
                        &mut self.protocol,
                        protocol,
                        direct::protocol_label(locale, protocol),
                    );
                }
            })
            .response
            .labelled_by(label.id);
        if previous != self.protocol {
            self.direct = DirectEditor::new(self.protocol);
            if let Some(ssh) = &mut self.ssh {
                ssh.password = Zeroizing::default();
            }
        }
    }
}

impl SshEditor {
    fn authentication(&mut self, ui: &mut Ui, locale: &Localizer, runtime: &Handle) {
        heading(ui, &locale.text("saved-authentication"));
        let (username, ()) = pair(
            ui,
            "username-and-authentication",
            240.0,
            |ui| {
                field(
                    ui,
                    &locale.text("saved-username"),
                    &mut self.username,
                    MAX_USERNAME_CHARS,
                )
            },
            |ui| {
                let label = ui.label(locale.text("saved-authentication-method"));
                egui::ComboBox::from_id_salt("server-authentication")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(locale.text(self.auth.message()))
                    .show_ui(ui, |ui| {
                        for auth in [Auth::Password, Auth::PrivateKey, Auth::Agent] {
                            ui.selectable_value(&mut self.auth, auth, locale.text(auth.message()));
                        }
                    })
                    .response
                    .labelled_by(label.id);
            },
        );
        if username.changed() {
            self.forward_agent = false;
            self.password = Zeroizing::default();
        }
        if self.auth == Auth::PrivateKey {
            field(
                ui,
                &locale.text("saved-key-path"),
                &mut self.private_key,
                MAX_PRIVATE_KEY_PATH_CHARS,
            );
            self.private_keys
                .show(ui, locale, runtime, &mut self.private_key);
        }
        if self.has_password {
            ui.checkbox(
                &mut self.clear_password,
                locale.text("saved-clear-password"),
            );
        }
        if self.auth == Auth::Password && !self.clear_password {
            let label = ui.label(locale.text("saved-password-on-save"));
            let mut output = controls::text_input(&mut *self.password)
                .password(true)
                .desired_width(f32::INFINITY)
                .char_limit(4096)
                .show(ui);
            output.state.clear_undoer();
            output.state.store(ui.ctx(), output.response.id);
            (*output.response).clone().labelled_by(label.id);
        } else {
            self.password = Zeroizing::default();
        }
    }

    fn options(&mut self, ui: &mut Ui, locale: &Localizer) {
        self.host_key_edited |= field(
            ui,
            &locale.text("saved-host-key-fingerprint"),
            &mut self.host_key,
            64,
        )
        .on_hover_text(locale.description("saved-host-key-fingerprint"))
        .changed();
        let label = ui.label(locale.text("saved-x11-forwarding"));
        egui::ComboBox::from_id_salt("server-x11-forwarding")
            .selected_text(locale.text(x11_message(self.x11_forwarding)))
            .show_ui(ui, |ui| {
                for mode in [
                    X11ForwardingMode::Off,
                    X11ForwardingMode::Untrusted,
                    X11ForwardingMode::Trusted,
                ] {
                    ui.selectable_value(
                        &mut self.x11_forwarding,
                        mode,
                        locale.text(x11_message(mode)),
                    );
                }
            })
            .response
            .labelled_by(label.id);
        let help = locale.description("saved-forward-agent");
        ui.checkbox(&mut self.forward_agent, locale.text("saved-forward-agent"))
            .on_hover_text(help.as_ref());
        if self.forward_agent {
            ui.label(RichText::new(help).small());
        }
    }
}

impl SftpEditor {
    fn fields(&mut self, ui: &mut Ui, locale: &Localizer, default_limits: SftpTransferPolicy) {
        const PATH_CHAR_LIMIT: usize = 4096;

        ui.weak(locale.description("saved-sftp-directories"));
        pair(
            ui,
            "sftp-paths",
            f32::INFINITY,
            |ui| {
                field(
                    ui,
                    &locale.text("saved-sftp-remote-directory"),
                    &mut self.remote_path,
                    PATH_CHAR_LIMIT,
                )
            },
            |ui| {
                field(
                    ui,
                    &locale.text("saved-sftp-local-directory"),
                    &mut self.local_path,
                    PATH_CHAR_LIMIT,
                )
            },
        );
        ui.add_space(6.0);
        heading(ui, &locale.text("saved-sftp-limits"));
        ui.checkbox(
            &mut self.use_custom_limits,
            locale.text("saved-sftp-custom-limits"),
        );

        let mut limits = self
            .limits
            .filter(|_| self.use_custom_limits)
            .unwrap_or(default_limits);
        ui.add_enabled_ui(self.use_custom_limits, |ui| {
            pair(
                ui,
                "sftp-limits",
                f32::INFINITY,
                |ui| {
                    let label = ui.label(locale.text("settings-bandwidth-limit"));
                    ui.add(
                        egui::DragValue::new(&mut limits.rate_limit_mib_per_second)
                            .range(0..=MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND),
                    )
                    .labelled_by(label.id)
                    .on_hover_text(locale.description("settings-bandwidth-limit"));
                },
                |ui| {
                    let label = ui.label(locale.text("settings-per-tab-transfers"));
                    ui.add(
                        egui::DragValue::new(&mut limits.per_tab_transfers)
                            .range(MIN_SFTP_PER_TAB_TRANSFERS..=MAX_SFTP_PER_TAB_TRANSFERS),
                    )
                    .labelled_by(label.id)
                    .on_hover_text(locale.description("settings-per-tab-transfers"));
                },
            );
        });
        if self.use_custom_limits {
            self.limits = Some(limits);
        }
    }
}

fn x11_message(mode: X11ForwardingMode) -> &'static str {
    match mode {
        X11ForwardingMode::Off => "saved-x11-off",
        X11ForwardingMode::Untrusted => "saved-x11-untrusted",
        X11ForwardingMode::Trusted => "saved-x11-trusted",
    }
}

pub(super) fn endpoint(
    ui: &mut Ui,
    locale: &Localizer,
    host: &mut String,
    port: &mut String,
) -> bool {
    let (host, port) = pair(
        ui,
        "endpoint",
        96.0,
        |ui| field(ui, &locale.text("saved-host"), host, MAX_HOST_CHARS),
        |ui| field(ui, &locale.text("saved-port"), port, 5),
    );
    host.changed() || port.changed()
}

fn section<R>(ui: &mut Ui, id: &'static str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = controls::section_frame(ui);
    ui.push_id(id, |ui| {
        frame
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(14.0, 5.0);
                ui.spacing_mut().interact_size.y = 28.0;
                contents(ui)
            })
            .inner
    })
    .inner
}

fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(16.0).strong());
    ui.add_space(4.0);
}

fn disclosure(
    ui: &mut Ui,
    key: &'static str,
    locale: &Localizer,
    default_open: bool,
    contents: impl FnOnce(&mut Ui),
) {
    egui::CollapsingHeader::new(RichText::new(locale.text(key)).size(16.0).strong())
        .id_salt(key)
        .default_open(default_open)
        .show_unindented(ui, |ui| {
            ui.add_space(8.0);
            contents(ui);
        });
}

fn pair<L, R>(
    ui: &mut Ui,
    id: &'static str,
    right_max: f32,
    left: impl FnOnce(&mut Ui) -> L,
    right: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let id = ui.make_persistent_id(id);
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let column = |ui: &Ui, id, width| {
        let rect = egui::Rect::from_min_size(ui.next_widget_position(), egui::vec2(width, 0.0));
        UiBuilder::new()
            .scope_id(id)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min))
    };
    if width < 440.0 {
        let left = ui
            .scope_builder(column(ui, id.with("left"), width), left)
            .inner;
        let right = ui
            .scope_builder(column(ui, id.with("right"), width.min(right_max)), right)
            .inner;
        (left, right)
    } else {
        let right_width = ((width - gap) / 2.0).min(right_max);
        ui.horizontal_top(|ui| {
            let left_width = width - gap - right_width;
            let left = ui
                .scope_builder(column(ui, id.with("left"), left_width), |ui| {
                    ui.set_min_width(left_width);
                    left(ui)
                })
                .inner;
            let right = ui
                .scope_builder(column(ui, id.with("right"), right_width), right)
                .inner;
            (left, right)
        })
        .inner
    }
}
