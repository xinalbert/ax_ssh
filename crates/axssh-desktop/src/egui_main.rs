#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    let logging = ax_ssh::logging::LoggingGuard::init()?;
    axssh_app::run_egui_preview(
        logging.directory().to_path_buf(),
        env!("CARGO_PKG_VERSION"),
        env!("AXSSH_BUILD_REVISION"),
    )
}
