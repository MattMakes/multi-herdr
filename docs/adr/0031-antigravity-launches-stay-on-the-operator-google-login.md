# Antigravity workers stay on the operator's Google login without skills

An Antigravity (`agy`) worker always runs on the operator's subscription
login (`crates/horch-core/src/harness/antigravity.rs`). An `agy` child
never receives the variables in `ANTIGRAVITY_FORBIDDEN_ENV`, on top of
`FORBIDDEN_ENV`, even when the worker's own environment holds them. Each
one moves `agy` off the operator's Google login: `GEMINI_API_KEY`,
`GOOGLE_API_KEY` and `GOOGLE_GEMINI_BASE_URL`, which sends model calls to
another endpoint. Only `agy` children lose them, because another harness or
a tool may need them.

`agy` has no flag or environment variable that points it at a skills
directory. It reads only the operator's global skills and the workspace
`.agents/`, both shared state. So horch exposes no skills to it, and an
`agy` teammate that names skills is refused before any pane exists, and
does not launch as a worker that silently lacks them.

## Consequences

- The keys are removed from the command, not just left unset. A removed
  key counts as taken, so the teammate env and the child env layers cannot
  add it back. An e2e test checks the child's environment.
- `agy` has no positional prompt. `--prompt-interactive` runs the opening
  prompt and stays in the TUI, while `-p` would exit after it. Beside
  `--conversation` it runs as a new turn of that conversation (agy 1.3.0),
  so a resume keeps the prompt.
- `agy models` lists model ids with an effort level appended, as in
  `gemini-3.8-flash-low`. An id with one runs without `--effort`, and a
  bare id needs `--effort`.
