# SFTP

## SftpWriteEvent — a late read could open the wrong file

- Scope and trigger — egui remote file activation after another request or disconnect.
- Cause — a successful read alone does not identify the pending user action.
  The tab can close while a blocking task prepares a private copy.
- Action — match the operation ID and path, then recheck the tab lifetime
  before invoking the system opener. Discard stale results.
- Verify — in [preview.rs](../../../../../crates/axssh-app/src/egui_preview/sftp/preview.rs),
  run `stale_read_cannot_trigger_an_open` and
  `disconnected_tab_discards_completed_copy`. Neither may launch an application.
