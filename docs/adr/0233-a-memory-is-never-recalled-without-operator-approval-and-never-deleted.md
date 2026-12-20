# A memory is never recalled without operator approval and never deleted

A worker or the orchestrator can only propose a memory. A proposal is never
recalled until the operator approves it in the review batch at run close.
The book seed principles that ship with horch start as `seed_pending` and
carry the marker "from a book, no evidence from us yet". They stay inactive
until the operator approves each one with `horch memory review --seed`.

horch hides a memory from recall at once, in the state `needs_recheck`, when
a cited file changed or is missing, when a newer decision supersedes it, or
when it has 3 or more recalls and more `harmful` than `helpful` marks
(`HARM_MIN_RECALLS` in `crates/horch-core/src/memory/lifecycle.rs`). Only the
operator brings it back, by re-confirm or rewrite. horch never deletes a
memory. The operator retires it, which records an end date and a reason and
keeps it in history.

## Consequences

- **A wrong memory reaches workers only after an operator approved it.** It
  then stops at the first changed citation or the harm rule.
- **The store only grows.** Rejected, retired and rewritten memories stay,
  so proof totals and the Memory view keep their full history.
- **Run close waits for the review** when memory was on.
  `--defer-memory-review` and `--abandon` let it close without one.
