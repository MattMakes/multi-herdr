# Issue triage: usage readers (#405, #406, #407)

Code read at the head of `fleet/issue-triage`.

## #405 VALID

Evidence:

- The test-only readers are still there: `crates/horch-core/src/usage.rs:242` (`u`), `:250` (`read_claude`), `:428` (`read_codex`), `:468` (`read_pi`). Each has `#[cfg(test)]`. The helpers `count_skills` (`:298`) and `find_key` (`:416`) are test-only too.
- Only tests call them: `usage.rs:679`, `:710`, `:731`, `:737`. `grep -rn "read_claude\|read_codex\|read_pi(" crates` finds no other caller.
- The live path is `read_session_events` (`usage.rs:625`), which calls `telemetry::readers::read_whole` (`crates/horch-core/src/telemetry/readers.rs:807`).
- The copies already drift from the live readers:
  - `usage.rs:496` sets `cache_write_1h: 0` for pi. The live `pi_tokens` splits `cacheWrite1h` out of `cacheWrite` (`readers.rs:614-615`).
  - `usage::read_pi` counts every message that has `usage`. The live `pi_usage` counts only `role` `assistant` or `toolResult` (`readers.rs:600-606`).

Worth fixing: yes
Value: medium
Effort: small
Reason: About 250 lines of dead parser code have tests that pass while the live readers behave differently.

Proposed fix: Delete `u`, `read_claude`, `read_codex`, `read_pi`, `count_skills` and `find_key` from `usage.rs`. Move the 3 tests to `read_session_events` with the `tests/fixtures/usage/*.jsonl` files, or delete each one that a `telemetry::readers` test already covers.

## #406 VALID

Evidence:

- The live pi reader accepts both spellings: `crates/horch-core/src/telemetry/readers.rs:613-623` (`pi_tokens`), for example `first_n(u, &["cacheRead", "cache_read_input_tokens"])`. The test-only copy at `usage.rs:494-498` does the same.
- `first_n` (`readers.rs:218`) takes the first key that is present. If both spellings appear, no token counts twice. An unknown spelling gives 0 tokens and no warning.
- The pi spelling is now confirmed. This machine has 374 pi 1.5.2 session files under `~/.pi/agent/sessions`. Their 477 `usage` objects all start with `"input","output","cacheRead","cacheWrite"`. 0 lines hold `input_tokens` or `cache_read_input_tokens`. 0 lines hold `cacheWrite1h`.
- `docs/specs/telemetry.md:239` names only the pi spellings.
- The Prime Agent spelling is not confirmed. The Prime fixture is assumed to be pi-like (`crates/horch-core/tests/fixtures/telemetry/README.md`, Prime row). This machine has no Prime session file.
- `tests/fixtures/usage/pi.jsonl` line 4 uses the Anthropic spelling only to test the fallback.

Worth fixing: yes
Value: low
Effort: small
Reason: The pi names are now known, so the Anthropic fallback hides nothing, but a pi version that renames a field still gives 0 tokens silently.

Proposed fix: Copy the key set of a real pi 1.5.2 `usage` object into the pi fixture, and drop the Anthropic spellings from `pi_tokens`. Keep the fallback for Prime until a Prime session file confirms its spelling. Then apply the same change to Prime.

## #407 VALID

Evidence:

- `has_transcript` still keeps its own list: `crates/horch-core/src/usage.rs:620-623`, `matches!(kind, K::Claude | K::Codex | K::OpenCode | K::Pi | K::Prime)`.
- `locate` keeps a second list as string arms: `crates/horch-core/src/telemetry/readers.rs:63-75` (`"claude"`, `"codex"`, `"pi" | "prime"`, `"opencode"`).
- The doctor calls `has_transcript`: `crates/horch/src/cmd/doctor.rs:389`.
- The test `has_transcript_agrees_with_the_telemetry_locator` (`usage.rs:908-920`) runs `locate` for every `HarnessKind::ALL` entry and fails if the 2 lists differ. A drift therefore fails `cargo test`. It does not reach a user.

Worth fixing: no
Value: low
Effort: small
Reason: The test already catches every drift for each `HarnessKind`, so a shared capability method saves 1 hand edit in a rare change.

Proposed fix: Leave it. If a new harness is added, add a `HarnessKind::reads_transcript()` that `locate` and `has_transcript` both use.
