# Issue triage 09: roster and core tests

## #384 VALID

Evidence: `codex_default_effort` (`crates/horch-core/src/roster/operator.rs:72`) splits each root line on `=`, compares the key text without unquoting it, and cuts the value at the first `#`. Tests in the patch prove 3 misreads: a quoted key `"model_reasoning_effort" = "high"` returns `None`, a value `"hi#gh"` returns `hi`, and a key line inside a `"""` multi-line string is read as a root key (a `[` line inside it also ends the root table). A dotted root key (`profiles.x.model_reasoning_effort`) is already read correctly.

Worth fixing: yes
Value: low
Effort: small
Reason: The fix is about 40 lines with no new dependency, but a real codex config.toml rarely has a quoted key, a `#` in an effort value or a multi-line string before the effort key.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/09.patch

The patch keeps a small parser for root-table string keys (option 2 of the issue): `codex_default_effort` skips multi-line string bodies, `unquote_key` strips quotes from a key, and `string_value` reads a quoted value up to its closing quote. Tests `a_quoted_key_and_a_hash_inside_a_quoted_value_are_read` and `a_multi_line_string_body_is_not_read_as_keys` fail without the fix.

## #385 SOLVED

Evidence: the test `roster_check_rejects_unknown_bundle_selection` (`crates/horch-core/src/roster/validation.rs:2713`) calls `Roster::check` on the whole built-in roster. In a debug build, `cargo test -p horch-core --lib roster_check_rejects_unknown_bundle_selection` reports `finished in 0.23s`. A whole-roster check no longer takes minutes. The test `roster_check_holds_skills_when_to_the_catalog` (`validation.rs:2723`) uses `check_teammate` because it checks a changed copy of `opus` that is not in the roster, not because of speed.

## #414 VALID

Evidence: `crates/horch-core/tests/baseline_oracles.rs:56` and `crates/horch-core/tests/skills_catalog.rs:120` each hold the same 88-name `SKIP_NEW_TEAMMATES` list (`diff` of the 2 lists is empty). Every new teammate needs an edit in both lists.

Worth fixing: yes
Value: medium
Effort: small
Reason: One 33-line manifest of A0 names deletes 2 lists of 88 names that grow with each new teammate, and a missing A0 oracle still fails.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/09.patch

The patch adds `crates/horch-core/tests/oracles/a0-teammates.txt` (the 33 names that have both a `launch/<name>.json` and a `<name>-research.txt` oracle). Both test files read it with `include_str!` and loop only over roster teammates in that set. The new test `every_a0_teammate_is_in_the_roster_with_a_launch_oracle` fails when an A0 name leaves the roster or loses its launch oracle.

## #415 VALID

Evidence: `ok` in `crates/horch-core/tests/execution_plan.rs:213` takes 7 arguments and carries `#[allow(clippy::too_many_arguments)]` at line 212. Clippy's `too_many_arguments` fires only above 7, and the repository has no `clippy.toml`.

Worth fixing: yes
Value: low
Effort: small
Reason: Removing 1 dead suppression line costs nothing and lets the lint fire if the builder grows.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/09.patch

## Outside my scope

None found.
