- The hook `rust-format` formats with the committed `rustfmt.toml` and the
  committed toolchain file. A file that git ignores no longer changes its result.
- When `codex` gives no version, a check in a sandboxed Claude pane waits for it
  only 1 time, and not again for each changed Rust file.
- An orchestrator whose pane starts again keeps its session record, also when a
  newer orchestrator of the same workspace ended before.
