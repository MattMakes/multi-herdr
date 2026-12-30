- Each teammate on the base `fleet-worker` now runs 3 built-in hooks:
  `keep-landed-work` and `rust-format` before `horch ledger finish`, and
  `check-ran-tests` after the check. The intake roles and the orchestrators have
  no hook. `horch hook off <id>` turns 1 hook off, and
  `horch hook off all` turns off all of them.
- `turn-gate` runs only in Claude Code, Codex, Antigravity and pi panes. In
  OpenCode and Prime panes, only the hooks of the ledger events run.
