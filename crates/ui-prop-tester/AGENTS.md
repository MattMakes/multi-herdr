# ui-prop-tester

## Purpose

A second binary of this workspace: property testing for web and terminal UIs. It drives Chromium or a pseudo-terminal with seeded random actions, checks temporal properties after every step, records a trace, replays it and shrinks a failing trace.

## Ownership

- `src/engine.rs`, `src/spec/`, `src/js/`: properties, action generators and the JavaScript runtime of a spec
- `src/browser/`, `src/terminal/`, `src/driver.rs`: the 2 drivers behind the `Driver` trait
- `src/fuzz.rs`, `src/shrink.rs`, `src/rng.rs`: fuzz campaigns, shrinking and the seeded generator
- `src/trace.rs`, `src/trace_cmd.rs`, `src/inspect/`: the trace file, `trace` and the timeline viewer
- `src/cli.rs`, `src/commands.rs`: the command line
- The spec is `docs/specs/ui-prop-tester.md`. The bundled skill `skills/ui-prop-tester/` holds the launcher `scripts/ui-prop-tester`, which builds this crate in a checkout

## Local Contracts

- A run is deterministic from its seed. Every trace and summary records the seed, and `--reproduce` replays a trace
- Exit codes: 0 for no violation, 1 for an operational error, 2 for a property violation (`EXIT_OK`, `EXIT_ERROR`, `EXIT_VIOLATION` in `src/lib.rs`)
- It is a clean-room program. Write no code comments, and add no licence text, notice file or upstream code
- It depends on no other crate of this workspace
- The engine, replay and shrinking run behind the `Driver` trait. `src/fake.rs` holds a fake driver, so their tests need no browser and no terminal
- A browser action returns after its effect is in the page. The scroll action sends `Input.synthesizeScrollGesture` (`src/browser/actions.rs`), which returns after the page has scrolled

## Work Guidance

- A change to a flag, an exit code or the trace format also changes `skills/ui-prop-tester/`. A file there changes the skill's digest and its catalog checks
- A browser test waits for a page condition (`wait_until` in `tests/browser_driver.rs`), not for a fixed time. A test that races a timer fails on a loaded machine

## Verification

- `cargo test -p ui-prop-tester --test <file>` for the area you changed
- A browser run of the tool needs Chrome, Chromium or Edge. A terminal run needs macOS or Linux

## Child KEYS Index

- None
