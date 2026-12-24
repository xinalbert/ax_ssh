# Terminal selection

## egui terminal selection disappears on unrelated output

- Scope and trigger — A new egui terminal snapshot arrives after local mouse selection.
- Cause — The frame revision advances even when the selected rows stay the same. Dirty row indexes only describe the delta from the previous worker snapshot, which the UI can skip.
- Action — Compare the viewport and the selected rows' shared identities between the last displayed snapshot and the incoming snapshot before clearing the selection.
- Verify — `terminal_output_preserves_selection_until_its_rows_change` checks copy after unrelated output and clearing after a skipped snapshot changed the selected row.
