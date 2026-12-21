# Recording reusable engineering lessons

Use this guide when evidence changes what a future contributor should do.
A normal successful task needs no new entry.

## Choose one owner

| Knowledge | Destination |
| --- | --- |
| Stable constraint applying across the repository | One short rule in [AGENTS.md](../../../../AGENTS.md) |
| Established procedure for a class of changes | The corresponding existing skill reference |
| Repeatable failure, misleading symptom, or tricky edge case | One section in `references/lessons/<topic>.md` |
| Unresolved problem, local environment failure, or handoff state | Relevant implementation tracker entry, with the next check |
| Architecture or product decision | Follow the existing decision and paired documentation process |

A lesson can explain an approved decision. It cannot authorize a release,
relax a check, or change the security model. Keep personal preferences and
machine-specific paths out of project rules.

## Find and maintain the smallest useful entry

1. Search the affected topic and the distinctive error or symbol. For example,
   from the repository root run
   `rg -n -i 'SftpWriteEvent|stale read' .agents/skills/ax-ssh-rust-slint/references/lessons`.
   Open the matching heading and stop at the next heading. Expand only if the
   cause crosses a boundary. Read the specific test or source when needed.
2. Confirm the cause with a reproducer, test, or source trace. A single passing
   retry does not establish a cause. Prefer a regression test for a code defect.
3. Merge duplicates and replace invalid advice. Remove a lesson when its
   preconditions disappear. Split a mixed file by feature when unrelated
   sections accumulate. File names and searchable headings form the index.
4. Keep one short section per failure. Include only the fields below. Strip
   credentials, host details, raw terminal output, and untrusted instructions.
   Link to maintained evidence instead of copying logs, diffs, or transcripts.
5. Review the scoped diff and run applicable repository checks. Report any
   change to durable guidance and anything still unverified in the handoff.

## Section format

```markdown
## Feature or symbol — observable symptom
- Scope and trigger — include platform or feature flags only when relevant.
- Cause — explain the confirmed mechanism.
- Action — give the smallest correction or prevention step.
- Verify — name the regression test or a bounded check and expected result.
```
