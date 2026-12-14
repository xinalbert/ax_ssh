//! AxSSH desktop application facade over its independent workspace crates.

pub use axssh_config::{config, credentials};
pub use axssh_core::terminal_dimensions;
pub use axssh_media::{audio, media};
pub use axssh_terminal::terminal;
pub use axssh_transport::{local_shell, serial, sftp, ssh, telnet, x_server};

pub mod logging;
