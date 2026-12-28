- horch starts no worker that then waits at the question "Trust this folder?".
  It takes the lock of the trust file only when the folder is not trusted yet,
  and waits up to 30 s for it. When horch cannot record the trust, the worker
  does not start, its pane closes, and the orchestrator gets a `BLOCKED:` line
  with the reason and what to do. This applies to Claude, Codex and
  Antigravity.
- `horch fleet` records the trust before it opens the workspace. Without a
  terminal on stdin, or when horch restarts an orchestrator, it stops with an
  error when it cannot record the trust. With a terminal it prints the reason
  and goes on, because a person can answer the question.
- A worker whose agent does not start now always sends the orchestrator a
  `BLOCKED:` line with the error, and its pane closes.
