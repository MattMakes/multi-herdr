# Memory is opt-in per fleet session and separate from the skill graph

No evidence shows yet that cross-run memory improves fleet outcomes, and a
flat dump of unverified notes can harm a worker: stale notes override the
ticket and past solutions anchor creative work. Memory is therefore off by
default. The operator turns it on for 1 fleet session with
`horch fleet --memory` or by answering the orchestrator's 1 question,
recorded with `horch memory session on`. The choice sets `memory_enabled` on
the run in the task ledger. When it is off, `horch ledger claim` prints no
memory text and no command writes to the memory store.

Memory lives in its own SQLite store (`<state root>/memory/memory.sqlite3`)
and in its own module, `horch_core::memory`, behind the `memory` cargo
feature. It shares no code, nodes or data with the skill graph: each can be
deleted or disabled without changing the other. Recall ranks by phrase
overlap and typed memory links. It uses no embeddings, no vector store and
no model service, until recorded proof data justifies otherwise.

## Consequences

- **The separation is a test.** `mem_separation_skills_never_references_memory`
  and `mem_separation_memory_never_references_skills` in
  `crates/horch-core/tests/arch_scan.rs` fail on a reference across the
  boundary. The `skills` tests run with `--no-default-features`, where the
  `memory` module does not exist.
- **Every run records whether memory was on**, so `horch memory stats` can
  compare runs with memory to runs without it.
- **Matching is deterministic.** The same task and the same store give the
  same memory index. A semantic match that shares no phrase is missed.
