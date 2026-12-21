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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalProgram {
    AxSsh,
    KittyGraphics,
}
impl TerminalProgram {
    fn name(self) -> &'static str {
        match self {
            Self::AxSsh => "AxSSH",
            Self::KittyGraphics => "AxSSH-KittyGraphics",
        }
    }
}
