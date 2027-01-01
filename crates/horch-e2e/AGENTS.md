# horch-e2e

## Purpose

Fake harness binaries and the hermetic end-to-end tests. The tests run the built `horch` against fakes of every agent CLI and of both pane hosts, with no network, no real agent and no herdr server.

## Ownership

- `src/bin/fake-*.rs`: 10 fakes (`claude`, `codex`, `opencode`, `pi`, `prime-agent`, `agy`, `herdr`, `hc`, `herdr-app`, `ollama`)
- `src/harness.rs`: `Harness`, the sealed root of each test, and `FAKES`, the map from command name to fake
- `src/hc_fake.rs`, `src/process.rs`: the shared state of `fake-hc` and `fake-herdr-app`, and process helpers
- `tests/`: the end-to-end tests

## Local Contracts

- Each test runs in its own `Harness` root with a sealed environment that is cleared of the operator's variables ([ADR 0135](../../docs/adr/0135-tests-run-sealed-from-the-host-and-the-e2e-harness-links-its-fakes.md)). The exception: tests of 1 file that only read can share 1 root through a `Weak` static, so that the last user runs the teardown (`shared_board` in `tests/run_board_api.rs`, [ADR 0135](../../docs/adr/0135-tests-run-sealed-from-the-host-and-the-e2e-harness-links-its-fakes.md)). A test that writes, spawns, focuses or deletes keeps its own root
- Two harnesses never share a root. The folder is `horch-e2e-<name>-<pid>-<token>`, and `unique_token` in `src/harness.rs` keeps the sequence of the process in the low 32 bits of the token, so 2 tests that start together differ at any clock reading. A shared root truncates a built fake and removes the other test's state
- A `bin/` entry is a link to the built fake in `target/`. On unix it is a symlink, never a hard link and never a copy
- Never write into a harness `bin/` entry. A write changes the built fake. Use `Harness::write_bin`. `check_built_fakes` fails the test when a built fake changed
- On Linux, `Harness::new` puts stand-in `bwrap` and `socat` scripts in `bin/`, so that a sandboxed Claude teammate starts. Neither one runs a sandbox. A test of the refusal calls `remove_linux_sandbox` first. The harness root keeps 8 characters of the name, so that the broker socket of a sandboxed pane stays within 103 bytes
- `with_git` also writes the fixture identity into `home/.gitconfig`. The `git` of a parent that works for its pane gets `HOME` and no `GIT_*` variable
- `Harness::new` configures 1 local Pi model in the scratch home. `fake-pi --list-models` uses the same model fixture
- Teardown ends every process the harness started ([ADR 0130](../../docs/adr/0130-e2e-teardown-ends-every-process-the-harness-started.md))
- `fake-herdr` runs each call detached under a state lock ([ADR 0131](../../docs/adr/0131-fake-herdr-runs-each-call-detached-under-a-state-lock.md))
- One `PaneHost` contract suite runs against `fake-herdr` and against `fake-hc` with `fake-herdr-app` (`tests/pane_host_contract.rs`). Change both fakes when the contract changes
- A launch command over 1000 bytes reaches a pane as a line that reads a `.launch-*` file, and the length follows the path of the checkout. So `fake-herdr` and `fake-hc` record the command of that file in `argv`, and `fake-herdr` also in `ran`. Both fakes have `typed`, the line that `horch` typed: `fake-herdr` for each `pane run`, `fake-hc` only when it replaced that line in `argv`. A test of the typed line reads `typed`
- `fake-herdr` records a `focus` call as a violation, except `agent focus`, which is what a Jump click of the telemetry page runs
- A new agent CLI needs a fake here and an entry in `FAKES`

## Work Guidance

- The tests run the built `horch` and do not rebuild it. Run `cargo build --workspace --bins` first, or they test a stale binary
- `HORCH_E2E_KEEP=1` keeps the temp dir of a test
- `tests/ddd_fleet_gate1.rs` links the host's `node` into the harness. It needs `node` on `PATH`
- After a write into a `bin/` entry by mistake, delete the damaged `target/debug/fake-*` and rebuild
- macOS kills a copied system binary (exit 137). Symlink it
- `sqlite3` reads an argument that starts with `-` as an option. Feed SQL on stdin
- More in the "Hermetic tests and fakes" and "e2e gotchas" sections of `docs/testing-and-gates.md`

## Verification

- `cargo build --workspace --bins && cargo test -p horch-e2e --test all <file>::`
- `scripts/verify-telemetry-e2e.sh` for the hermetic telemetry story (`tests/scenario.rs`)
- Against a real isolated `herdr-core`: `HORCH_LIVE_HC=1 cargo test -p horch-e2e --test all pane_host_contract:: -- --ignored`

## Child KEYS Index

- None
