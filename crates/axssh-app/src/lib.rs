//! Desktop application and UI-to-domain integration.

mod app;
mod connection_latency;
mod credential_reads;
mod credential_tasks;
mod file_icons;
mod file_open;
mod forwarding_rules;
mod local_file_identity;
mod remote_edit_files;
mod session_groups;
mod session_transfer;
mod sftp_paths;
mod sftp_uploads;
mod system_icons;
mod terminal_render;
mod terminal_targets;

pub use app::run;
