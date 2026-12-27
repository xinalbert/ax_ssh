# Terminal selection and clipboard

## Adjacent egui terminal clicks count as a line selection

- Scope and trigger — Fast local clicks across neighboring terminal cells, pointer buttons, or panes.
- Cause — egui counts recent pointer releases using time and proximity across the window. Its click count does not identify a terminal cell or its input route.
- Action — Count completed local primary clicks in the owning pane and reset the count on a cell change, drag, or intervening mouse action. Resolve the selected range in the worker against the displayed revision.
- Verify — `click_sequence_requires_consecutive_local_primary_clicks_in_one_cell` covers neighboring cells, a secondary click and a pane switch. `terminal_selection_copies_words_paths_and_logical_lines` checks the resulting text across soft wraps.

## egui terminal selection disappears on unrelated output

- Scope and trigger — A new egui terminal snapshot arrives after local mouse selection.
- Cause — The frame revision advances even when the selected rows stay the same. Dirty row indexes only describe the delta from the previous worker snapshot, which the UI can skip.
- Action — Compare the viewport and the selected rows' shared identities between the last displayed snapshot and the incoming snapshot before clearing the selection.
- Verify — `terminal_output_preserves_selection_until_its_rows_change` checks copy after unrelated output and clearing after a skipped snapshot changed the selected row.

## egui terminal right-click pastes twice

- Scope and trigger — Right-click paste in the egui terminal with eframe's WGPU backend.
- Cause — `RequestPaste` can return text after an intervening raw input pass. A synthetic empty paste in that pass starts a clipboard read before eframe delivers the text in a later pass.
- Action — Send one clipboard intent to the clicked terminal's worker. The worker reads text or images for the same pane.
- Verify — `delayed_native_paste_does_not_also_trigger_a_clipboard_read` covers the empty pass and the delayed text event. `right_click_copies_selection_and_pastes_in_the_clicked_pane` checks that only the clicked pane receives one intent.

## CopyText succeeds but the system clipboard stays unchanged

- Scope and trigger — With eframe defaults disabled, right-click paste can still work through the worker's direct arboard read.
- Cause — Without the clipboard feature, egui-winit stores copied text in an internal string. A test observing only the CopyText command misses this failure.
- Action — Enable eframe's clipboard feature explicitly. Check the resolved egui-winit features, since arboard can also enter the dependency graph independently.
- Verify — Run the CI egui dependency check and paste a terminal selection into a different application on the native desktop.
