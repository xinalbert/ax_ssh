//! Desktop frontends and UI-to-domain integration.

#[cfg(feature = "slint-ui")]
extern crate self as ax_ssh;

#[cfg(feature = "slint-ui")]
pub(crate) use axssh_config::{config, credentials};
#[cfg(feature = "slint-ui")]
pub(crate) use axssh_core::terminal_dimensions;
#[cfg(feature = "slint-ui")]
pub(crate) use axssh_media::{audio, media};
#[cfg(feature = "slint-ui")]
pub(crate) use axssh_terminal::terminal;
#[cfg(feature = "slint-ui")]
pub(crate) use axssh_transport::{local_shell, serial, sftp, ssh, telnet, x_server};

#[cfg(feature = "slint-ui")]
mod app;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod connection_latency;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod credential_reads;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod credential_tasks;
#[cfg(feature = "egui-preview")]
mod egui_preview;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod file_icons;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod file_open;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod forwarding_rules;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod local_file_identity;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod remote_edit_files;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod session_groups;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod session_transfer;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod sftp_paths;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod sftp_uploads;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod system_icons;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod terminal_render;
#[cfg(any(feature = "slint-ui", feature = "egui-preview"))]
mod terminal_targets;

#[cfg(feature = "slint-ui")]
pub use app::{configure_window_lifecycle, run};

#[cfg(feature = "egui-preview")]
pub use egui_preview::run as run_egui_preview;
