//! Session transports and SSH/SFTP workers.

pub mod local_shell;
pub mod serial;
pub mod sftp;
pub mod ssh;
pub mod telnet;
pub mod x_server;

mod terminal_input;

// Keep xterm terminfo compatibility while identifying the implemented graphics
// capability to clients that use TERM_PROGRAM, including Codex 0.179.
const TERMINAL_PROGRAM: &str = "AxSSH-KittyGraphics";
