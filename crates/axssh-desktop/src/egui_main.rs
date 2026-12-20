#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    let _logging = ax_ssh::logging::LoggingGuard::init()?;
    axssh_app::run_egui_preview()
}
