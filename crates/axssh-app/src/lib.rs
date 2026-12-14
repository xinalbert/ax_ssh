//! Slint desktop application and UI-to-domain integration.

extern crate self as ax_ssh;

pub(crate) use axssh_config::{config, credentials};
pub(crate) use axssh_core::terminal_dimensions;
pub(crate) use axssh_media::{audio, media};
pub(crate) use axssh_terminal::terminal;
pub(crate) use axssh_transport::{local_shell, serial, sftp, ssh, telnet, x_server};

mod app;

pub use app::{configure_window_lifecycle, run};
