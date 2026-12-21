# Implementation tracker

## validate_tracking_docs.py — invalid transition syntax

- Scope and trigger — monthly change entries with prose in `计划状态变更`.
- Cause — the validator parses that field as a state transition, even when the
  prose accurately describes progress.
- Action — use `无` when no tracked step changed state. Otherwise record the
  actual transition, for example `E4: pending -> in_progress`. Put partial
  progress under `执行内容` and pending acceptance under `验证结果`.
- Verify — rerun the tracker validator. Compare errors by heading and field
  because prepending an entry changes the numbering of older entries.
