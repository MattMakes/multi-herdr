# 20: Build the operator review tool `horch review`

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `crates/horch-core/src/review/`, `crates/horch/src/cmd/review/`, `crates/horch-e2e/tests/review.rs`, `docs/specs/operator-review.md`

Spec: `docs/specs/operator-review.md`

## Goal

`horch review <FILE> [--slug <SLUG>] [--target <spec|map>]` works as the spec states, in full: the operator reads a spec or a ticket map in the terminal, adds notes to line ranges, finishes with approved, annotated or dismissed, the notes file is written, and the orchestrator gets 1 mail line.

## Context

- The operator approved the build on 2026-11-30 and ordered the full implementation, not a subset.
- The notes file contract is `docs/specs/task-ledger.md` section 5.5b (landed in this run). The tool writes exactly that format.
- The 5 open questions of the spec are decided. Each decision is option 1:
  - Q1: 3 test seams. Pure functions (notes writer, blob hash, slug, target and round resolver) and the key state machine are in `crates/horch-core`.
  - Q2: a hidden flag `--scripted-stdin` feeds key lines through the same loop as the live terminal. The end-to-end test uses it.
  - Q3: when notes exist and the operator chooses approved, the tool asks for confirmation. Confirmed approved keeps the notes in the file.
  - Q4: the mail sender is `operator`. The line is `[operator] NOTE: Review <target> round <n> is <result>: ai_docs/plans/<slug>/review-<target>-<n>.md`.
  - Q5: the blob SHA-1 is computed in pure Rust over the loaded bytes. No new crate. No `git` subprocess.
- Prior art: `crates/horch/src/cmd/telemetry/` (pure `on_key`, `draw_buf`, `TestBackend`), `crates/horch/src/cmd/messaging.rs` (`tell_as`), `crates/horch-e2e/tests/`.
- Ticket 23 changes `crates/horch/src/main.rs` after this ticket. Keep your change of `main.rs` to the command wiring.

## Steps

1. In `docs/specs/operator-review.md`, replace the section "Open Questions" with a section "Resolved questions" that states the 5 decisions above. Check: the file has no "Recommendation" line.
2. Write the tests of seam 1 first, then the pure module `horch_core::review`. Check: the output for the example of `docs/specs/task-ledger.md` section 5.5b is equal to the example, byte for byte.
3. Write the tests of seam 2 first, then the state machine and the renderer. Cover each case of the spec section "Testing Decisions". Check: frames render at 20x6 and 120x40.
4. Add the command to `crates/horch/src/main.rs` and the terminal runner in `crates/horch/src/cmd/review/`. The live loop restores the terminal on each exit path, also on a panic and on Ctrl-C.
5. Write the end-to-end test of seam 3 with `--scripted-stdin`.
6. Document the command: 1 paragraph in `docs/specs/task-ledger.md` section 5.5b, and 1 line where the Review gate text names the notes file (`teammates/_base/fleet-orchestrator.md`). Do not edit `skills/orchestrate/SKILL.md`. If a golden or oracle test fails only because of this text, bless it and read the diff.
7. Run the Check line.

## Constraints

- No new crate dependency. `scripts/check-deps.sh` stays unchanged.
- No browser, no network, no server, no daemon.
- The tool works on Linux, macOS and Windows (the Windows build is in CI).
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- Each user story of the spec has 1 or more tests; the DONE summary maps story numbers to test names.
- `horch review --help` prints the usage of the spec.

## Report

Run `horch ledger finish`, then `horch ledger done`.
