# Test goldens and oracles are frozen captures of the old output

The golden files and behaviour oracles of the horch-core integration tests
are captures of what the code produced at a known commit. A test run only
reads them. It never rewrites or refreshes them from the current output,
because a test that rewrote its own expected file could not fail. A diff
against a golden or an oracle means the behaviour changed. This covers the
briefing goldens in `crates/horch-core/tests/golden/`
(`tests/golden_prompts.rs`), the `assess_pool` golden
(`tests/r_routing_assess.rs`), the quota reply parser golden
(`tests/r_routing_parsers.rs`) and the A0 oracles in
`crates/horch-core/tests/oracles/` (`tests/baseline_oracles.rs`, ARC-01).

The briefing goldens hold the text of today, not the text of the first
capture. On 2026-12-22 they were captured again with no briefing change in the
same commit. Until then they held the first text, and the test applied each
later change to it as an old and a new text. The expected value became a chain
of about 15 nested replacements in a file of 2956 lines, and each briefing
edit added to it.

## Consequences

- Each briefing golden is compared byte for byte against what the roster
  renders now. If a `.md` file in `teammates/_base/` is edited, the tests
  fail. Prompt text is a deliberate change, not a side effect of touching
  code.
- A change to a briefing changes its goldens in the same commit. Run 1 test
  of `golden_prompts.rs` with `HORCH_BLESS=1`, then read the diff of the
  golden files. That diff is the review, so it must show only the change that
  was meant. The reason goes in
  [ADR 0123](0123-briefing-changes-carry-the-incident-that-caused-them.md).
- The test cannot tell a golden that was blessed by mistake from one that was
  blessed on purpose. The old and new text pairs could, and that check is
  given up. The review of the golden diff takes its place.
- 3 values depend on the machine or on the roster, so a golden names them and
  the test fills them in: `{host}`, `{roster}` and `{idea_writers}`. A new
  teammate changes no golden.
- The `execpolicy-*.txt` goldens keep the first capture and have no bless,
  because an existing `~/.codex/execpolicy` must not get a 2nd copy of a rule
  on upgrade.
- The `assess_pool` golden holds state, reason, worst window and headroom
  for every reading in the quota fixtures. The parser golden holds the
  parsers' output for odd replies as well as real ones. Both were written
  by the code before the #153 refactor.
- The A0 oracles record what the pre-refactor code does. Later phases move
  the call sites in `baseline_oracles.rs`, never the expected files.
  `HORCH_BLESS=1` writes the oracles. It was for the A0 baseline only.
- `World::new` in `baseline_oracles.rs` points `HORCH_STATE_DIR` and
  `HORCH_DATA_DIR` into the temp world, so no launch reads the host's real
  state (a Codex v1 model catalog, for one). These keys stay out of
  `PINNED`: `pinned_header` writes `PINNED` into every frozen oracle as
  `_pinned_env`, so a new key there would change every oracle.
