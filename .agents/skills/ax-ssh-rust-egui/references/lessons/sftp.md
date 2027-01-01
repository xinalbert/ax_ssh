# SFTP

## SftpWriteEvent — a late read could open the wrong file

- Scope and trigger — egui remote file activation after another request or disconnect.
- Cause — a successful read alone does not identify the pending user action.
  The tab can close while a blocking task prepares a private copy.
- Action — match the operation ID and path, then recheck the tab lifetime
  before invoking the system opener. Discard stale results.
- Verify — in [preview.rs](../../../../../crates/axssh-app/src/app/sftp/preview.rs),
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

## SFTP recovery fixture — the replacement connection resets before the host key

- Scope and trigger — a loopback test reconnects after stopping a download worker.
- Cause — a session error from the first peer can exit a serial accept loop.
  On macOS, canonicalizing the temporary directory before comparing it with the
  checkpoint can also change the path spelling.
- Action — run fixture peers as separate tasks under the listener's `JoinSet`.
  Assert the checkpoint destination against the original requested path.
- Verify — `sftp_resume_to_exact_destination_reuses_the_checkpoint_prefix`
  completes the second handshake and resumes at the recorded offset.

## SFTP recovery fixture — shutdown recovers a zero-byte offset

- Scope and trigger — the loopback resume test interrupts a download after
  the first remote read.
- Cause — `Progress` counts bytes queued for the local writer. Cancellation can
  arrive before the writer accepts the first chunk, leaving a zero-byte checkpoint.
- Action — keep subsequent remote reads gated and wait for the local `.part`
  file to contain bytes before requesting shutdown with checkpoint preservation.
  Open the partial file and query its handle for the length. NTFS directory
  entries can report zero while the writer still holds the file open.
- Verify — `sftp_resume_to_exact_destination_reuses_the_checkpoint_prefix`
  checks for an incomplete nonempty checkpoint, resumes at the saved offset,
  and compares the published file with the full remote content.

## SFTP transfer toolbar — counts elided with unused space

- Scope and trigger — egui transfer filters and batch actions share one row.
- Cause — fixed button caps and a fixed breakpoint can elide localized labels
  even when the toolbar has room.
- Action — measure labels using the button style and budget for gaps. Move
  inline actions into the batch menu before shrinking the filters.
- Verify — the transfer toolbar regression checks painted labels at wide,
  compact, and narrow widths, with a longer translation and larger count.

## SFTP batch completion — filtered files left a status banner

- Scope and trigger — an upload or download finishes after transfer filters
  skip files or folders.
- Cause — the batch adapter treated skips as reasons to publish a persistent
  summary. Upload discovery could also record a filter match as its first issue.
- Action — clear the status message when the active batch ends. Record transfer
  and scan failures in the bounded result history. Count filter matches during
  discovery without recording them as issues.
- Verify — the recursive download and default upload filter regressions cover
  silent exclusions. The directory scan failure regression checks Failed history.

## SFTP transfer panel — the last task is clipped at the bottom of the scroll range

- Scope and trigger — The transfer splitter leaves a short viewport below the
  toolbar and column headings.
- Cause — egui's 64-point default minimum scroll height can exceed the clipped
  list viewport. It then uses the larger height to calculate the bottom offset.
- Action — Allow the transfer list scroll area to shrink to its available height.
- Verify — `short_transfer_panel_scrolls_the_last_task_fully_into_view` scrolls a
  short transfer panel by mouse wheel and checks the final task's text bounds.

## SFTP directory refresh — an in-flight read could drop a transfer update

- Scope and trigger — a completed transfer needs to refresh a directory while
  the egui pane is reading or changing directories.
- Cause — a directory read already in flight can contain a listing from before
  the write. Starting a second read immediately can fail as busy, and a single
  pending path can lose a relevant update during navigation.
- Action — retain refresh requests for the displayed path and any in-flight
  destination. After the read, refresh only the path the pane actually displays.
  Keep in-progress address edits across a same-directory refresh.
- Verify — run `destination_refresh_coalesces_and_waits_for_a_pending_read`
  and `a_same_directory_refresh_preserves_the_address_draft`.
