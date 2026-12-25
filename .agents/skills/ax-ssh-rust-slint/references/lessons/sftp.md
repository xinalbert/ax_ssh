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

## Exact-destination download recovery

- Scope and trigger — a saved SFTP download is requeued after reconnection.
- Cause — ordinary exact-destination downloads are also used for application
  opens and file-manager promises, so that request leaves checkpoint recovery
  disabled.
- Action — use `request_resume_sftp_download` with the original transfer ID
  and local destination. The transport checks the authenticated origin and
  validates the saved prefix before continuing.
- Verify — `sftp_resume_to_exact_destination_reuses_the_checkpoint_prefix`
  reconnects a loopback session, checks the continuation offset and compares
  the published file with the complete remote contents.
