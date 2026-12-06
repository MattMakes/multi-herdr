# Dead code the compiler cannot see fails a text check

clippy with `-D warnings` rejects a private item that nothing uses. It does
not judge a `pub` item of a library crate, an item under
`allow(dead_code)`, a script, a fixture, or a test file that no suite runs.
A sweep on 2026-12-05 found more than 70 dead items in those places.
`scripts/deadcode/dead_lint.py check` now fails on each of them, in the
gate (`dead_code` in `scripts/phase-gate.sh`) and in CI (the `scripts` job).

The check reads the tracked files as text and works on names. A name that
appears nowhere but in its own definition is dead. A `pub` name that
appears only in test code is test-only: it moves behind `#[cfg(test)]`,
where the compiler tracks it, or it is recorded as a test seam. No
maintained tool does this through the compiler for a whole workspace, and
the repository keeps its checks in-tree.

`scripts/deadcode/keep.json` lists what stays on purpose, 1 entry per item,
each with a reason. An entry that matches no finding fails the check, so an
entry cannot outlive its reason.

`scripts/script-tests.sh` is the 1 list of the suites that are not Rust.
The gate and CI both call it, so they cannot run different suites, and the
check fails on a test file that the list does not cover.

## Consequences

- **The check errs toward silence.** Any mention of a name counts as a use:
  in a string, in an attribute, and for a script also in a Markdown file. A
  dead item that shares its name with a live one is not found.
- **Two kinds of dead code are out of its reach**: a `pub` field that
  nothing reads, and an enum variant that nothing constructs. A sweep by
  hand finds those.
- **`horch-e2e` is a test crate.** A use from its own tests counts as a use.
- **A copied file is not read as definitions** (`copied_files` in
  `skills/copied.json`). It stays as its source wrote it.
- **A test run must not write into `skills/`.** The build bundles every
  non-dot file under it (`collect_skill_files` in
  `crates/horch-core/build.rs`), so a `__pycache__` there would change a
  skill digest. `scripts/script-tests.sh` turns bytecode off. The hark
  tests start child processes with a clean environment, which write
  bytecode all the same, so the runner tests a temporary copy of
  `skills/hark` and `skills/sound-sourcing`.
- **The hark engine tests take about 6 minutes.** The runner starts them
  only when a file under `skills/hark/` or `skills/sound-sourcing/` differs
  from `main` and the hark venv exists. It prints a `skipped:` line with
  the reason if not.
