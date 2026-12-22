# Spec: mutation tests for values that cross a boundary

Status: approved by the operator on 2026-12-05; implemented on the branch `test/mutation-tests`.
Origin: the review of PR #469. Section 6 lists where this text was corrected against the code.

## 1. Why

PR #469 fixed a bug that had been in the product since the first commit: `horch spawn` wrote the
resolved teammate into the worker's brief, `Teammate::persona` is `#[serde(skip)]`, and the
supervisor read the teammate back with an empty persona. Nothing failed. Every worker ran without
the text of its teammate file.

The review then found that the fix had the same weakness as the bug: with the write of the persona
removed, every test still passed, because a roster fallback on the read side hid the loss.

Both have one shape: a value crosses a boundary (a JSON file, a field-by-field copy, a layered
lookup, a permission check), and a default or a fallback on the other side turns its loss into a
quiet wrong answer. A test of the happy path cannot see that. A test passes this spec only when a
named mutation of the production code makes it fail.

## 2. Rules for every requirement

1. Each requirement names a mutation. The test must fail when that mutation is applied to the
   production code, and pass without it. The author applies the mutation by hand, runs the test,
   records the result, and reverts it. A mutation is never committed.
2. A test sets every value it checks to something that differs from the default on the reading
   side. A value equal to the default proves nothing.
3. A table test names the field or branch of each failing row in its message.
4. Where the requirement says "complete", the test fails when a new field or branch is added
   without a row. Use an exhaustive struct pattern (no `..`) or the keys of the serialized value.
5. Tests take the names `mut_NN_*`, so `scripts/check-req-coverage.sh` finds them.
6. A requirement marked "behaviour" changes the product. It gets its own commit and a line under
   `## Unreleased` in `CHANGELOG.md`. All other requirements add tests only.
7. No test reads the real environment. Tests of `ANTHROPIC_API_KEY` removal use a fake value in a
   `MapEnv` or a built `Command`, as the existing ones do.

## 3. Requirements

Paths are relative to `crates/`. Line numbers are those of `main` at `49b3f49b`.

### Group 1: the brief

`ExecutionService::write_brief` (`horch-core/src/execution/service.rs`) is the only production
writer of a brief. `Brief` (`horch-core/src/messaging/brief.rs`) gives most fields a default on
read.

| ID | Requirement | Mutation | Notes |
|---|---|---|---|
| MUT-01 | A spawn through `ExecutionService` writes every field of the brief with the value from the plan and the context. The table is complete: every key of the serialized brief has a row. | In `write_brief`, set 1 field to `None` or its default. Repeat for each field. | PR #469 added this test to `horch-core/tests/r_execution_service.rs`, with a `persona` row. It is on `main`. |
| MUT-02 | The supervisor acts on each defaulted field of the brief: `teammates_dir`, `state_dir`, `ledger_db`, `workdir`, `report_to`, `controller`, `worker_id`, `backend`, `bin_overrides`, `claude_bin`, `codex_bin`, `resolved`. For each, a test shows a behaviour of the worker side that differs between the default and a set value. | At the place that reads the field, replace the read with the default. Repeat for each field. | Find each reader first (`lifecycle.rs`, `Brief::transport_env`, `harness/launch.rs`). A field with no reader is a finding: report it, do not invent a use. |

### Group 2: the substituted teammate

`merge` (`horch-core/src/routing/decision.rs:69`) builds the teammate that runs when a fallback
replaces the requested one.

| ID | Requirement | Mutation | Notes |
|---|---|---|---|
| MUT-03 | Every field that `merge` takes from the requested teammate has the requested value in the result, with the two inputs different in every field. | Delete 1 copy line of `merge`. Repeat for each line. | |
| MUT-04 | Every other field of the result has the fallback's value. The table of MUT-03 and MUT-04 is complete over the fields of `Teammate`. | Add a copy line for a fallback-owned field (`model`, `agent`, `sandbox`, `tools`). | A new `Teammate` field must not compile or pass without a decision on its owner. |
| MUT-05 | `system_prompt` and `system_prompt_text` come from the requested teammate when the fallback's agent is Claude, and are `None` otherwise. | Invert the condition. Swap the 2 branches. | |
| MUT-06 | `effort` is the requested effort when it is valid for the fallback's agent and model, and the fallback's effort otherwise or when none was requested. | Always take the requested effort. Always take the fallback's. | Tests exist near `decision.rs:591`. Keep them; add what the mutations show is missing. |

### Group 3: checks that must not fail open

| ID | Requirement | Mutation | Notes |
|---|---|---|---|
| MUT-07 | Each refusal of `spawn_only_check` (`horch/src/cmd/spawn.rs`) has a test that reaches that refusal and no other. | Delete 1 refusal. Repeat for each. | List the refusals from the code; the review saw `--resume` and a changed `HORCH_TEAMMATES_DIR`. |
| MUT-08 | Behaviour. A pane that is registered as a worker role keeps its limits when its brief cannot be read or has no `resolved` teammate. With a readable brief, `spawn_only` and `sandbox` come from the roster entry named by `brief.teammate`. With no readable brief, `horch spawn` is refused with a message that names the role. The orchestrator pane, which has no brief, is not affected. | Make `caller()` return `None` for a worker pane. | Before the fix `caller()` returned `None` in both cases, and `spawn_only_check` and `sandboxed` then treated the caller as unrestricted. A worker pane is a role other than `orchestrator` that has a brief file, or a live execution record in its workspace. A pane that `horch register` named with no spawn behind it (the panes of `horch orchestration`) has neither and is not affected either. The roster entry comes from the same layered roster the worker loads: the caller's `HORCH_TEAMMATES_DIR` and the brief's `teammates_dir`. |
| MUT-09 | Each place that removes `ANTHROPIC_API_KEY` from a child process has its own test: the harness launch (`horch-core/src/harness/launch.rs`), the network git commands (`vcs/network.rs`), `runtime/machine.rs`, the pane shell command for unix and for PowerShell (`workspace/paneshell.rs`), and the worker's agent environment (`execution/lifecycle.rs`). | Remove the removal at 1 place. Repeat for each. | Some of these tests exist. Search for other places that start a harness or `claude`, and cover each. The harness launch removes the key in `Harness::build_command` (`harness/mod.rs`), and the shared removals are `runtime::process::scrub_child_env` and the filter of `runtime::process::inherit_env`. `execution/lifecycle.rs` removes nothing itself: the worker's agent command is built by `harness::launch::agent_command`. Further places that start a harness: the quota probes (`routing/quota_probe.rs`), the Codex model catalog (`harness/codex.rs`), the harness updater (`harness/update.rs`), the Prime status command (`harness/prime.rs`), `opencode session list` (`harness/opencode.rs`) and `codex queue` (`messaging/channel.rs`); the last 2 did not remove the key. The marketplace git runner (`horch-marketplace/src/git.rs`) has its own list. |
| MUT-10 | There is 1 definition of the forbidden environment names, or a test that fails when the lists differ. | Empty 1 of the `FORBIDDEN_ENV` lists. | There are 3: `horch-core/src/harness/launch.rs`, `horch-core/src/vcs/network.rs` and `horch-marketplace/src/git.rs`. `ANTIGRAVITY_FORBIDDEN_ENV` is a different list. |

### Group 4: precedence

| ID | Requirement | Mutation | Notes |
|---|---|---|---|
| MUT-11 | In `PaneWorker::load_roster`, the `resolved` teammate of the brief wins over the roster entry of the same name, and the roster entry is used when the brief has none. | Swap the 2 arms. Always use the roster. | The persona precedence is covered by PR #469 (`written_brief_persona_takes_precedence_over_the_roster`). |
| MUT-12 | `Roster::load_layered` applies its layers in the documented order. With 1 teammate name defined in every layer, each layer wins over all layers before it. | Reverse the order of 2 adjacent layers. Repeat for each adjacent pair. | Read the order from the code: the built-in roster, then `~/.config/horch/teammates`, then `HORCH_TEAMMATES_DIR`, then the explicit directory (in a worker, the brief's `teammates_dir`), which is the last overlay. |
| MUT-13 | `Brief::overrides` and `Brief::from_json` resolve `claude_bin` and `codex_bin` against `bin_overrides` in 1 fixed order, tested with different values on both sides, for both fields. | Swap which side wins. | |

### Group 5: fields that serialization skips

| ID | Requirement | Mutation | Notes |
|---|---|---|---|
| MUT-14 | A JSON round trip of a `Teammate` with every field set returns the same value in every field except `persona`. | Add `#[serde(skip)]` to another field. Remove it from `persona`. | This pins the contract that PR #469 relies on. Complete over the fields of `Teammate`. |
| MUT-15 | No production code reads a `Teammate` or a `Base` from JSON, apart from an allow-list that names each place and how it gets the skipped text back. | Add a `serde_json::from_str::<Teammate>` in production code. | A source scan in `horch-core/tests/arch_scan.rs` fits. The brief is on the list. |
| MUT-16 | `first_push` (`horch-core/src/messaging/mail.rs:64`) has the value that the code after a reload expects, and the behaviour that depends on it is correct for mail read back from the store. | Invert the value that a reloaded mail gets. | Find what `first_push` controls first. A wrong behaviour after reload is a finding to fix under rule 6. It decides whether the mail courier of `horch` (`horch/src/cmd/mail.rs`) sends a mail's full text once more: only mail whose first push failed gets it. `Mail::pending` sets it from the pushed marker, and the behaviour after a reload is correct. |

## 4. Tooling

`cargo-mutants` generates operator, return-value and match-arm mutations. It does not generate
most of the struct-literal and field-copy mutations of groups 1 and 2, which is why those are
hand-written tables. Version 27 deletes a field from a struct expression only when the expression
has a `..` base, so the `Brief` literal of `write_brief` and the copy lines of `merge` get none.

- `.cargo/mutants.toml` limits the run to these files. `horch-core` is too large for a whole-crate
  run.
  - `horch-core`: `execution/service.rs`, `routing/decision.rs`, `messaging/brief.rs`
  - `horch-core`, the skill graph modules of PR #519 (section 7): `skill_graph/gaps.rs`,
    `skill_graph/graph.rs`, `skill_graph/loader.rs`, `skill_graph/mod.rs`, `skill_graph/render.rs`,
    `skill_graph/schema.rs`, `skill_graph/validate.rs`, and 1 file for each unit of search:
    `skill_graph/search/mod.rs`, `search/tokenize.rs`, `search/index.rs`, `search/score.rs`,
    `search/propagate.rs`, `search/teammates.rs`, `search/load_first.rs`, `search/params.rs`,
    `search/synonyms.rs`, `search/findability.rs`, `telemetry/query/skill_graph.rs`,
    `telemetry/skill_loads.rs`
  - `horch`: `cmd/spawn.rs`
- `just mutants` runs it, 1 run per file with `--no-config -f <file>`: the file globs of the
  config and of `-f` add up, and in 27.1.0 the field-deletion mutants ignore `-F`. The run of
  `cmd/spawn.rs` is limited to the functions of section 3 (`caller`, `runs_as_worker`,
  `roster_entry`, `sandboxed`, `spawn_only_check`), because the 192 mutants of the whole file take
  well over 45 minutes. It is not part of `just gate` or CI.
- The `horch-core` lines of the recipe pass `-- --lib --test all` and skip no test.
  `grs_44_hfr_hunt_is_registered_exempt_and_executable` reads the comments of `hfr_bench.py` with
  `comment_lint.scan` on the file path and not with `git ls-files`, so it passes in the copy of the
  tree that `cargo mutants` makes, which has no `.git`.
- A filtered run (`-- skill_graph`) is quick, but a test that is unrelated to the mutant can fail
  under the load of the run (for example `taskledger::watchdog::tests::in_03_idle_for_9_min_59_s_is_not_nudged`).
  Such a failure is not a kill. Read the failing test in the log of each mutant that the full suite
  catches, and write a test for the mutant when only an unrelated test caught it.
- The PR that adds the tests reports the caught and missed counts of 1 run per file, and either
  kills each missed mutant in the functions of section 3 or says why it is equivalent.

## 5. Done

1. `scripts/check-req-coverage.sh` reports `ok` for MUT-01 to MUT-16.
2. The PR body has 1 row per mutation applied: the mutation, the test, killed or not.
3. `cargo test --workspace --locked`, release Clippy with `-D warnings`, `cargo fmt --all --check`
   and `scripts/comments/comment_lint.py check` pass.
4. No production file differs from `main`, except for requirements marked "behaviour", findings
   fixed under rule 6, and the extraction of a command builder that a MUT-09 test needs to reach
   the removal (`vcs/network.rs`, `runtime/machine.rs`, `harness/prime.rs`). Each such extraction
   keeps the behaviour.

## 6. Corrections made against the code

- MUT-08: the rule for a worker pane, and why the panes of `horch orchestration` are not affected.
- MUT-09: where the harness launch removes the key, that `execution/lifecycle.rs` removes nothing
  itself, and the further places found; 2 of them did not remove the key.
- MUT-10: 3 `FORBIDDEN_ENV` lists, not 2.
- MUT-12: `HORCH_TEAMMATES_DIR` is not the last overlay; the explicit directory is.
- MUT-16: the line of `first_push` is 64, and what it controls.
- Section 4 and section 5 item 4: what cargo-mutants 27 generates, how `just mutants` scopes a run,
  and the command builders extracted for MUT-09.

## 7. Skill graph search and the modules of PR #519

Each subsection holds the rows of 1 change. The rules of section 2 apply to every row.


### 7.1 BM25 ranking

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-17 | A short skill that matches exactly outranks a long skill that holds the word. | Set `B` (`horch-core/src/skill_graph/search/params.rs`) to 0. | `mut_17_a_short_skill_that_matches_exactly_outranks_a_long_skill_that_holds_the_word` kills it. |
| MUT-18 | A repeated word helps with diminishing effect. | In `saturate` (`search/score.rs`), return the term frequency in full. | `mut_18_a_repeated_word_helps_with_diminishing_effect` kills it. |
| MUT-19 | A rarer word ranks its skill higher. | In `Corpus::word_rarity` (`search/index.rs`), return 1 for every word. | `mut_19_a_rarer_word_ranks_its_skill_higher` kills it. |
| MUT-20 | A match in the id or a trigger beats the same word in a description. | In `Field::weight` (`search/index.rs`), return 1 for every field. | `mut_20_a_match_in_the_id_beats_the_same_word_in_a_description` and `mut_20_a_match_in_a_trigger_beats_the_same_word_in_a_description` kill it. `Field::weight` names each field in an arm and has no catch-all arm. |
| MUT-21 | A long ticket text ranks as well as its title. | In `text_match` (`search/score.rs`), divide the word score and the phrase bonus by the number of query words. | `mut_21_a_long_ticket_text_ranks_as_well_as_its_title` kills it at the long text. The text lead of `x-strong` is 6 words, so a project boost does not decide the order. |
| MUT-22 | A whole trigger phrase beats its words in another order. | In `phrase_bonus` (`search/score.rs`), return 0. | `mut_22_a_whole_trigger_phrase_beats_its_words_in_another_order` kills it. |
| MUT-32 | The parts of a hit sum to its score. | In `ScoreBreakdown::total` (`search/score.rs`), leave 1 part out. 1 run per part. | `mut_32_the_parts_of_a_hit_sum_to_its_score` kills the 5 runs. Its request sets a persona and a project, and the test checks that each part is not 0 on some hit. |
| MUT-33 | With `--persona`, a hit names the persona's strongest link. | In `name_persona_links` (`search/mod.rs`), always report `none`. | `mut_33_with_a_persona_a_hit_names_the_persona_s_strongest_link` kills it. |


### 7.2 Word forms and synonyms

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-23 | A plural, an "-ing" form and an "-ed" form each find the base word. | In `Query::new` (`horch-core/src/skill_graph/search/tokenize.rs`), leave the query words unfolded, so only the index folds. 1 run per ending. | `mut_23_a_plural_with_s_finds_the_base_word`, `mut_23_a_plural_with_es_finds_the_base_word`, `mut_23_a_plural_with_ies_finds_the_base_word`, `mut_23_an_ing_form_finds_the_base_word` and `mut_23_an_ed_form_finds_the_base_word` kill it. |
| MUT-24 | An ending is kept when its stem is not a word of the corpus. | In `Folder::is_fold` (`search/tokenize.rs`), remove the vocabulary check. | `mut_24_an_ending_stays_when_its_stem_is_not_a_word_of_the_corpus` kills it: "str" then finds the skill that says "string". |
| MUT-25 | A pair on the exception list stays apart. | In `Folder::is_fold` (`search/tokenize.rs`), ignore the exception list. | `mut_25_a_pair_on_the_exception_list_stays_apart` kills it: "miss" then also finds the skill that says "missing". |
| MUT-26 | A synonym finds its group, below an exact match. | In `unit_hits` (`search/score.rs`), drop the synonym hit. Then set `SYNONYM_DISCOUNT` (`search/params.rs`) to 1. | `mut_26_a_synonym_finds_its_group_below_an_exact_match` and `mut_26_a_phrase_synonym_finds_the_skill_that_writes_the_phrase` kill both runs. Without the discount the synonym match ties the exact match, and the name order puts it first. `mut_26_sfx_finds_godot_sound_design_through_its_synonym_in_the_top_5` kills the 1st run on the bundled corpus. |
| MUT-27 | A document with the word and its synonym scores the larger, not the sum. | In `unit_hits` (`search/score.rs`), add the synonym score to the exact score. | `mut_27_a_skill_with_the_word_and_its_synonym_scores_the_larger_not_the_sum` kills it. The 2 skills tie without the sum. |
| MUT-40 | The validator refuses a synonym term in 2 groups and a group of 1 term, and reports a term that no document holds. | In `Checker::groups` (`search/synonyms.rs`), accept a term in 2 groups. Then accept a group of 1 term. In `check_word_lists`, drop the unheld-term warning. | `mut_40_a_synonym_term_in_2_groups_is_refused`, `mut_40_a_group_of_1_term_is_refused` and `mut_40_a_term_that_no_document_holds_is_a_warning_not_a_problem` kill the 3 runs. |
| MUT-41 | The reason names the synonym that caused a match, and a hit counts its matched query words. | In `synonym_hit` (`search/score.rs`), leave the synonym out of the reason. Then, in `unit_hits`, report a matched count of 0 for a synonym match. | `mut_41_the_reason_names_the_synonym_that_matched` kills the 1st run. `mut_41_a_synonym_match_counts_in_matched` kills the 2nd. |


### 7.3 Eligibility

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-28 | A teammate that is not offered, or whose `offer_when` does not match the project, is left out and counted. | In `TeammateNode::offered_in` (`horch-core/src/skill_graph/graph.rs`), pass `offered: true`. Then pass an empty `offer_when`. In `teammate_hits` (`search/teammates.rs`), report a count of 0. | `mut_28_a_teammate_not_offered_or_off_project_is_left_out_and_counted` kills the 3 runs. The teammate that is not offered would rank first. `TeammateNode::offered_in` calls the roster rule `offered_in` and holds no copy of it. |
| MUT-29 | A strong link gives `eligible`. A weak link or an unmatched conditional link gives `related`. | In `gives_eligible` (`search/teammates.rs`), return true for every link type. Then return true for every `conditional` link. | `mut_29_a_strong_link_gives_eligible_and_a_weak_link_gives_related` kills the 1st run. `mut_29_a_conditional_link_is_strong_only_when_its_when_matches` kills the 2nd. Both teammates of each test link the same skill. |
| MUT-30 | A `brief_description` match needs 2 query words for `eligible`. | Set `ELIGIBLE_IDENTITY_WORDS` (`search/params.rs`) to 1. | `mut_30_a_brief_description_needs_2_query_words_for_eligible` kills it. |
| MUT-31 | Generic teammates appear only in `fallbacks`. | In `place` (`search/teammates.rs`), put a generic teammate in the main list. | `mut_31_a_generic_teammate_is_only_in_the_fallbacks` kills it. The generic teammate would rank first. |
| MUT-39 | `--limit` sets the number of teammates, and `--file` adds the ticket text to the query. | In `search` (`horch/src/cmd/teammatescmd.rs`), apply the limit to skills. In `query_text`, ignore the file. | `mut_39_limit_sets_the_number_of_teammates_and_not_of_skills` kills the 1st run with a limit of 1. `mut_39_file_adds_the_ticket_text_to_the_query` kills the 2nd. |
| MUT-72 | An eligible teammate starts together only when its fit is `START_TOGETHER_SHARE` (0.6) or more of the best fit. The fit is the score times the share of the query that its name and `brief_description` hold. | Set `START_TOGETHER_SHARE` (`search/params.rs`) to 0. | `mut_72_an_eligible_teammate_under_the_share_of_the_first_is_not_started_together` kills it: `one-dev` is eligible, names 1 word of the query and has a fit under the share. |
| MUT-73 | A `related` teammate and a generic fallback never start together. | In `start_together` (`search/teammates.rs`), drop the `eligible` class filter. | `mut_73_a_related_or_generic_teammate_is_never_started_together` kills it: `loose-dev` is `related` and its fit is over the share. `mut_75_no_teammate_starts_together_without_eligibility` also kills it. |
| MUT-74 | Of 2 eligible teammates with the same non-empty set of gating skill links, only the one with the better fit starts together. | In `start_together`, never count 2 teammates as the same job. | `mut_74_of_2_teammates_with_the_same_gating_links_only_the_better_fit_starts` kills it: `full-dev` joins the set beside `ring-dev`. |
| MUT-75 | At most `START_TOGETHER_LIMIT` (4) teammates start together. | Set `START_TOGETHER_LIMIT` to 5. | `mut_75_at_most_4_teammates_start_together` kills it with 6 eligible teammates of equal score. |
| MUT-76 | The text output prints the set after the teammates, 1 teammate on each line with its reason, and the closing line only for 2 or more. | In `print_start_together` (`horch/src/cmd/teammatescmd.rs`), print the closing line for 1. Then do not call `print_start_together`. | `mut_76_text_prints_no_closing_line_for_1_teammate` kills the 1st run. Both `mut_76_*` tests kill the 2nd. |
| MUT-77 | The JSON output has `start_together`, the names in rank order. | In `search`, give `SearchView` an empty `start_together`. | `mut_77_json_lists_the_start_together_names_in_rank_order` kills it. |
| MUT-78 | The skills line names only the skill hits that the `LOAD FIRST` rule of `load_first.rs` calls confident. | In `skills_to_name` (`search/mod.rs`), keep every hit. | `mut_78_the_skills_to_name_are_the_confident_hits_of_the_query` (core) and `mut_78_text_names_the_confident_skills_on_1_line` (CLI) kill it. |
| MUT-79 | The orchestrator briefing holds the 6 start together rules in place of the old search line. | Put the old `horch teammates search` line back in `teammates/_base/fleet-orchestrator.md`. | `mut_79_the_orchestrator_briefing_differs_only_where_sanctioned` in `golden_prompts.rs` kills it: it compares the whole briefing with the golden and the named blocks. |


### 7.4 Confident match

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-34 | A confident match needs 2 matched words, 1 of them in the id, a trigger or a topic trigger, a text score of at least 1.25 times each later hit and 0.6 of the first hit, and a place in the top 10 for the full text. | In `is_confident` (`horch-core/src/skill_graph/search/load_first.rs`), remove `matched >= MIN_MATCHED_WORDS`. Then remove `key_match`. Then remove the ratio over the later hits. In `confident_matches`, remove `by_both.contains(id)`. Then give `is_confident` only the next hit. Then set `MIN_SHARE_OF_FIRST_HIT` to 0. | `mut_34_a_confident_match_needs_2_matched_words`, `mut_34_a_confident_match_needs_a_word_in_the_id_or_a_trigger`, `mut_34_a_confident_match_needs_a_margin_over_the_next_hit` and `mut_34_a_confident_match_needs_a_place_in_the_top_10_for_the_full_text` kill the first 4 runs. `a_link_to_a_weak_hit_does_not_make_1_of_2_equal_matches_confident` kills the 5th. `load_first_drops_a_match_far_weaker_than_the_first` kills the 6th. |
| MUT-35 | `LOAD FIRST` is the same with 20 unrelated skills added. | In `confident_matches`, put a fixed score cut-off back: a text score of at least 10, a lexical score of at least 8 and a margin of 7 over the next hit. | `mut_35_load_first_is_the_same_with_20_unrelated_skills_added` kills it: without the 20 skills the fixed cut-off names nothing. |
| MUT-71 | When the claim has a persona and the hit has no link to it, a confident match needs 2 matched words in the id, a trigger or a topic trigger. | In `is_backed` (`horch-core/src/skill_graph/search/load_first.rs`), return true. Then drop the link condition. | `mut_71_an_unlinked_match_needs_2_words_in_the_id_or_a_trigger` kills both runs. |


### 7.5 Findability

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-36 | A skill that is valid and linked but not findable fails the check. | In `findability` (`horch-core/src/skill_graph/validate.rs`), return no results. Then set `SKILL_TRIGGER_RANK` (`search/findability.rs`) to the top 10. | `mut_36_a_skill_whose_trigger_only_it_holds_passes` and `mut_36_a_valid_linked_skill_whose_trigger_5_others_hold_fails_with_its_query_and_rank` kill the 1st run. The 2nd test kills the 2nd run: 5 skills hold the trigger in their id, trigger and description, so the skill ranks 6th. |
| MUT-37 | A built-in miss is a problem. A user-origin miss is a warning and a `not_findable` gap row. | In `FindabilityOutcome::of` (`validate.rs`), swap the 2 outcomes of a miss. | `mut_37_a_builtin_miss_is_a_problem_and_a_user_miss_is_a_warning_with_a_gap_row` kills it. |
| MUT-38 | Search finds every bundled skill and every built-in teammate by its own cues. There is no list of exceptions. | Set `SKILL_TRIGGER_RANK` (`horch-core/src/skill_graph/search/findability.rs`) to 1. | `mut_38_search_finds_every_bundled_skill_and_builtin_teammate_by_its_own_cues` kills it. The row had a baseline of known misses before. The list became empty, and it is deleted. |
| MUT-42 | A skill that no eligible, offered, non-generic teammate with a strong or weak link reaches fails the orchestrator side, and a teammate fails when a gating link does not return it. | In `Finder::skill` (`search/findability.rs`), skip the orchestrator side. Then, in `Finder::teammate`, skip the gating links. | `mut_42_a_skill_that_no_eligible_teammate_reaches_fails_the_orchestrator_side` and `mut_42_a_skill_linked_only_by_a_hidden_teammate_names_the_missing_link` kill the 1st run. `mut_42_a_teammate_fails_when_a_gating_link_does_not_return_it` kills the 2nd. `mut_42_an_orchestrator_only_skill_is_exempt_from_the_orchestrator_side` fails when the exemption is removed. |
| MUT-43 | The teammate scaffold prints the check command for the new name. | In `new` (`horch/src/cmd/teammatescmd.rs`), print nothing after the file is written. | `mut_43_the_teammate_scaffold_prints_the_check_command_for_the_new_name` kills it. |


### 7.6 Graph inputs and assembly

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-44 | A link gets its type from the activation policy: explicit gives `expects`, phase gives `in_phase`, offered gives `may_use`. A skill that the teammate does not name gets no link. | In `policy_type` (`horch-core/src/skill_graph/graph.rs`), map 1 policy to another type. 1 run per policy. | `mut_44_each_activation_policy_gives_its_link_type` kills the 3 runs. The `Available` arm gives no link. Changing it to a type is equivalent: `plan.activated` never holds `Available`, because `split_catalog` puts those refs in `plan.available`. |
| MUT-45 | A `skills_when` entry gives a `conditional` link that carries its file glob. | In `teammate_links`, drop the glob. Then make the link `expects`. | `mut_45_a_skills_when_entry_gives_a_conditional_link_with_its_glob` kills both. |
| MUT-47 | A `body_ref` link exists only for a `skill_links` entry with `body_source` whose skill is not activated. | In `teammate_links`, remove the `body_source` condition. Then remove the activated condition. | `mut_47_a_body_ref_needs_a_body_source_and_a_skill_that_is_not_activated` kills both. |
| MUT-48 | A teammate that names an unknown skill is reported, and its other links stay. | In `assemble_checked`, drop the unknown skill rows. Then drop the teammate. | `mut_48_a_user_teammate_that_names_an_unknown_skill_gives_1_finding` kills both. |
| MUT-49 | The class of a link comes from `skill_links`, else gating for strong and `blocks` links and informational for weak links. | In `new_link`, ignore the stated class. Then swap the 2 defaults of `LinkType::default_class`. | `mut_49_a_link_class_in_skill_links_overrides_the_default` kills the 1st, `mut_49_each_link_source_gets_its_type_and_default_class` the 2nd. |
| MUT-50 | A logic graph is fresh when its digest matches with or without the `sha256:` prefix, stale when it differs, missing with no file, invalid when it does not parse. | In `freshness`, report every graph fresh. Then keep the prefix in the compare. In `skill_node_of`, report an invalid graph as fresh. | `mut_50_the_graph_state_follows_the_digest_and_the_parse` kills the 3. `mut_50_a_stale_digest_warns_and_is_a_gap_but_no_problem` also kills the 1st. |
| MUT-70 | A user teammate, an operator skill or an installed skill has the origin `user`, a built-in one `builtin`. A skill whose files cannot be read still has a node. | In `origin_of` (`loader.rs`), give every skill `builtin`. In `dir_map`, give a user teammate `builtin`. In `roster_teammates`, give a built-in teammate `user`. In `Inputs::load`, drop the skill that cannot be read. | `mut_70_a_user_skill_has_the_user_origin` kills the 1st. `mut_70_a_user_teammate_has_the_user_origin_and_a_builtin_teammate_the_builtin_origin` kills the 2nd and the 3rd. `mut_70_an_installed_skill_whose_folder_is_gone_keeps_its_node` kills the 4th. |


### 7.7 Validator

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-51 | The validator refuses an unsupported schema version, a graph with no entry trigger and a skill link to a skill outside the catalog. | In `header_problems` (`horch-core/src/skill_graph/validate.rs`), remove each check. 1 run per check. | `mut_51_an_unsupported_schema_version_is_refused`, `mut_51_a_graph_with_no_entry_trigger_is_refused` and `mut_51_an_unknown_link_target_is_refused` kill 1 run each. |
| MUT-52 | A procedure or workflow needs a scene, a reference needs a scene or a topic, a scene needs a step. | In `kind_problems`, drop `Procedure` from the scene arm, then drop `Workflow`, then remove the reference arm. In `part_problems`, remove the step check. | `mut_52_a_procedure_without_scenes_is_refused`, `mut_52_a_workflow_without_scenes_is_refused`, `mut_52_a_reference_without_scenes_or_topics_is_refused` and `mut_52_a_scene_without_steps_is_refused_at_the_scene` kill 1 run each. `kind_problems` names each `SkillKind` in an arm and has no catch-all arm. |
| MUT-53 | A step or topic id is lowercase kebab-case and unique in its skill. | In `part_id`, remove each check. | `mut_53_a_step_id_that_is_not_kebab_case_is_refused` and `mut_53_a_duplicate_step_id_is_refused_at_the_second_one` kill 1 run each. |
| MUT-54 | A `needs` entry names a step that exists, and `needs` form no cycle. The message names the cycle. | In `needs_problems`, remove the check. In `cycle_problems`, remove the check, then print no path. | `mut_54_needs_on_an_unknown_step_is_refused` kills the 1st. `mut_54_a_needs_cycle_is_refused_and_named` kills the 2nd and the 3rd. |
| MUT-55 | A source file outside the skill, inside `graph/` or missing is a problem. A section that is no heading is a warning. | In `LogicCheck::source_ref`, remove each check. In `sections`, make the warning a problem. | `mut_55_a_source_file_outside_the_skill_is_refused_as_outside` kills the 1st: without the check, "does not exist" fires for a file that exists. `mut_55_a_source_file_in_graph_is_refused`, `mut_55_a_dead_source_file_is_refused` and `mut_55_a_section_that_matches_no_heading_is_a_warning_at_its_source` kill the others. |
| MUT-56 | A `skill_links` entry is refused for an unknown skill, an empty `when`, or a skill that nothing activates and no `body_source` explains. An activated skill without an entry is refused. | In `teammate_problems`, remove each check. | `mut_56_a_teammate_link_to_an_unknown_skill_is_refused`, `mut_56_a_teammate_link_with_an_empty_when_is_refused`, `mut_56_a_phantom_teammate_link_without_body_source_is_refused` and `mut_56_an_activated_skill_without_a_link_entry_is_refused` kill 1 run each. |
| MUT-57 | A named target that does not exist is refused, `--require-all` makes a missing graph a problem, and a named target reports only its own problems. | In `target_problems`, remove the unknown skill rule, the unknown teammate rule and the `--require-all` rule. In `narrow`, remove the filter of problems, of stale warnings and of logic warnings. | `mut_57_a_named_skill_without_a_graph_or_unknown_is_refused` kills the skill and `--require-all` runs. `mut_57_an_unknown_named_teammate_is_refused` kills the teammate run. `mut_57_a_named_target_reports_only_its_own_problems` kills the 3 `narrow` runs: the fixture gives the other skill a problem, a stale warning and a logic warning. |
| MUT-58 | A problem names the file and the line of the key at fault. | In `ValidationProblem::new`, report line 1 for every problem. | `mut_58_a_skill_that_differs_from_the_folder_is_refused_at_its_line` kills it. |
| MUT-59 | A required step that needs a conditional step that is not optional gives a warning. | In `conditional_need_warnings`, drop the warning. | `mut_59_a_required_step_that_needs_a_conditional_step_is_a_warning` kills it. |


### 7.8 Gap report and telemetry

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-46 | A disabled skill gives a `blocks` link, and a `blocks` link is no coverage. | In `teammate_links` (`horch-core/src/skill_graph/graph.rs`), skip the `blocks` link. Then in `coverage` (`gaps.rs`), count a `blocks` link as coverage. | `mut_46_a_skill_whose_only_link_is_blocks_is_an_unlinked_skill` kills both. Under the 2nd, the skill loses its `unlinked_skill` row. |
| MUT-60 | The gap report has a row for an unlinked skill, a stale graph, a missing graph, a teammate that expects more than 3 skills and an unknown skill. | In `build_gap_report`, remove each kind. 1 run per kind. Then move `OVERLOADED_EXPECTS` to 4, then to 2. | `mut_60_the_gap_report_ranks_every_category_deterministically` kills the runs of the first 4 kinds and the limit 4. `mut_60_a_teammate_that_names_an_unknown_skill_is_a_high_gap` kills the unknown skill run. `mut_60_a_teammate_with_3_expects_is_not_overloaded_and_1_with_4_is` kills the overloaded run and both limit runs. |
| MUT-61 | Gaps are ordered by severity, then by impact with the larger first. Impact is linking teammates plus measured loads. | In `rank`, sort impact ascending. Then in `build_gap_report`, leave the loads out of impact. | `mut_61_telemetry_loads_raise_the_impact_weight` kills both: the loads put `c3` and `c2` before `c1`, which sorts first by name. |
| MUT-62 | A finding that targets a step or a topic names that part. Any other finding names the skill. | In `finding_gaps`, always name the skill. Then name the part for a target that is no step and no topic. | `mut_62_a_finding_names_its_step_or_topic_and_else_the_skill` kills both. `kind_weight` names each `GapKind` and `FindingCode` in an arm and has no catch-all arm. |
| MUT-69 | A strong link with 3 or more eligible sessions and a load rate under 0.25 is a `low_usage` gap. A weak link never is. | In `low_usage` (`horch-core/src/telemetry/query/skill_graph.rs`), move `LOW_USAGE_SESSIONS` to 4, then to 2. Move `LOW_USAGE_RATE` to 0.26, then to 0.24. Change `>=` to `>`, then `<` to `<=`. Then include weak links. | `mut_69_a_strong_link_with_3_sessions_and_a_rate_under_a_quarter_is_low_usage` kills the 7 runs. Its links have 2 sessions, 3 sessions, and rates 1 of 4, 6 of 25 and 13 of 50. `gaps_add_low_usage_and_filter_by_each_field` also kills the sessions 4, `>` and weak link runs. |


### 7.9 Renderers, step report and skill load

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-63 | The trigger list holds at most 12 lines and 1,600 bytes, and 1 last line counts the triggers left out. | In `CuePicker::take` (`horch-core/src/skill_graph/render.rs`), remove the line limit. Then remove the byte limit. Then in `render_trigger_list`, drop the count line. | `mut_63_the_trigger_list_caps_lines_and_names_the_omitted_count` kills the line limit and the count line runs. `mut_63_the_trigger_list_caps_bytes_before_lines_for_long_conditions` kills the byte limit run. |
| MUT-64 | The trigger list shows gating links first and, inside a class, 1 trigger of each skill before a second, and never a `blocks` link. | In `CUE_ROUNDS`, skip the first round. Then in `persona_cues`, show `blocks` links. | `mut_64_inside_a_class_the_trigger_list_shows_1_trigger_of_each_skill_before_a_second` kills the first run. It has 7 gating skills of 2 triggers each, and the first triggers of `skill-06` are deeper than the second triggers of the others: without the first round, the cap of 12 lines leaves out `skill-06`. `mut_64_the_trigger_list_orders_by_link_strength_then_depth_and_drops_blocked_skills` kills the second run. |
| MUT-65 | A trigger condition is cut at 120 characters with its white space collapsed. | In `trigger_line`, remove the cut. | `mut_65_the_trigger_list_cuts_a_condition_at_120_characters_and_collapses_white_space` kills it. Its condition has runs of spaces and tabs, and the cut falls inside a word. |
| MUT-66 | A reference skill without scenes prints a topic map. Any other skill prints a step map with each step's `when`, `do`, `check`, `needs` and optional flag, and the 2 report commands. | In `render_step_map`, swap the choice. Then in `push_step` and `step_map`, leave out each line in turn: `when`, `do`, `check`, `needs`, the optional flag, the report line, the skip line. | `mut_66_render_step_map_lists_scenes_steps_and_the_report_command` kills the 8 runs. `mut_66_render_step_map_prints_a_topic_map_for_a_reference_skill` also kills the swap. |
| MUT-67 | `horch ledger step` refuses an unknown skill and an unknown step and names the valid ids, accepts the `horch:` prefix, and a later report of a step replaces the earlier one. | In `checked_skill` (`horch/src/cmd/taskledger.rs`), remove the unknown skill refusal. Then remove the unknown step refusal. Then keep the `horch:` prefix. Then in `record_skill_step` (`horch-core/src/taskledger/tasks.rs`), keep both reports. | `mut_67_step_refuses_an_unknown_skill_and_a_bad_status`, `mut_67_step_checks_the_step_id_against_the_logic_graph_of_the_skill` and `mut_67_step_records_a_done_report_that_show_prints` kill the first 3 runs in that order. `mut_67_a_later_report_of_a_step_replaces_the_earlier_one` kills the last run. |
| MUT-68 | `horch skills read` prints the step map after the skill text and records 1 skill load. `--raw` leaves the map out. | In `read` (`horch/src/cmd/skillscmd.rs`), record no load. Then print the map with `--raw`. Then never print the map. | `mut_68_each_read_records_one_skill_load` kills the first run. `mut_68_raw_and_named_file_reads_print_the_exact_bytes` kills the second run. `mut_68_read_appends_the_step_map_after_skill_md` kills the third run. |


### 7.10 Whole-file runs

The runs used the test filter `skill_graph` (`telemetry/query/skill_graph.rs` and `telemetry/skill_loads.rs`
add `telemetry_query_events`, and `skill_loads.rs` also its unit tests). Each mutant that the filtered run
missed was confirmed against the full suite (`-- --lib --test all`). The 2nd table is the run after the
change of the term lookup in `search/index.rs`. The 3rd table is the last run, on the final code. Mutants
of the files with the 2nd and 3rd run are the sum of the caught, missed and unviable columns. Those runs
do not record timeouts.

| File | Mutants | Caught | Missed in the first run | Unviable | Timeout |
| --- | --- | --- | --- | --- | --- |
| `skill_graph/render.rs` | 61 | 56 | 4 | 1 | 0 |
| `skill_graph/schema.rs` | 21 | 16 | 2 | 3 | 0 |
| `skill_graph/validate.rs` | 112 | 103 | 2 | 7 | 0 |
| `telemetry/query/skill_graph.rs` | 193 | 87 | 25 | 81 | 0 |
| `telemetry/skill_loads.rs` | 18 | 12 | 3 | 3 | 0 |
| `skill_graph/search/params.rs` | 3 | 3 | 0 | 0 | 0 |
| `skill_graph/search/tokenize.rs` | 37 | 37 | 0 | 0 | 0 |
| `skill_graph/search/index.rs` | 80 | 69 | 5 | 6 | 0 |
| `skill_graph/search/score.rs` | 107 | 84 | 19 | 4 | 0 |
| `skill_graph/search/propagate.rs` | 118 | 97 | 18 | 2 | 1 |
| `skill_graph/search/mod.rs` | 26 | 21 | 4 | 1 | 0 |
| `skill_graph/search/synonyms.rs` | 62 | 50 | 7 | 5 | 0 |
| `skill_graph/search/findability.rs` | 63 | 50 | 7 | 6 | 0 |
| `skill_graph/search/load_first.rs` | 43 | 39 | 3 | 1 | 0 |
| `skill_graph/search/teammates.rs` | 86 | 72 | 5 | 9 | 0 |

A 2nd run followed a change of the term lookup in `search/index.rs`. It had the same filter:

| File | Mutants | Caught | Missed in the filtered run | Unviable | Timeout |
| --- | --- | --- | --- | --- | --- |
| `skill_graph/search/index.rs` | 95 | 83 | 4 | 8 | not recorded |
| `skill_graph/search/score.rs` | 105 | 99 | 2 | 4 | not recorded |
| `skill_graph/search/teammates.rs` | 86 | 70 | 7 | 9 | not recorded |

The last run covered the 7 files of `search/` that tickets 54 and 56 changed. It used the form `env -u
HORCH_TEAMMATES_DIR cargo mutants --no-config --cargo-arg=--locked -j 4 -o <dir> -f <file> -- --lib --test
all -- skill_graph`, then `--iterate` with `-- --lib --test all` on the misses. `score.rs` and `index.rs`
changed no more after their run, and only tests were added after it, so a later test can only turn a miss
into a catch. The sources of `params.rs`, `load_first.rs` and `findability.rs` did not change.

| File | Mutants | Caught, filtered run | Missed, filtered run | Caught by the full suite | Missed after the full suite | Unviable |
| --- | --- | --- | --- | --- | --- | --- |
| `skill_graph/search/params.rs` | 3 | 3 | 0 | 0 | 0 | 0 |
| `skill_graph/search/tokenize.rs` | 60 | 60 | 0 | 0 | 0 | 0 |
| `skill_graph/search/index.rs` | 140 | 120 | 9 | 1 | 8 | 11 |
| `skill_graph/search/score.rs` | 117 | 111 | 2 | 2 | 0 | 4 |
| `skill_graph/search/teammates.rs` | 115 | 103 | 2 | 1 | 1 | 10 |
| `skill_graph/search/load_first.rs` | 39 | 38 | 0 | 0 | 0 | 1 |
| `skill_graph/search/findability.rs` | 69 | 62 | 0 | 0 | 0 | 7 |

The 9 mutants that the 2nd run missed in the filtered run and that no full suite run had checked (line
numbers of the 2nd run), and what happened to each:

| Mutant | Result |
| --- | --- |
| `score.rs:38` `+=` to `-=` on the persona line of `ScoreBreakdown::add_scaled` | Code deleted. Both callers pass persona `0.0`, so the line cannot change an output. |
| `score.rs:38` `+=` to `*=`, same line | Code deleted, as above. |
| `teammates.rs:39` `>=` to `<` in `strongest_link_ids` | New test `mut_83_the_persona_link_of_a_skill_that_it_names_twice_is_the_stronger_one`. |
| `teammates.rs:61` guard of `project_glob` to `true` | New test `mut_86_a_file_glob_link_gives_no_project_score_when_no_project_file_matches_it`. The full suite caught it only through a watchdog test that failed under load, which is no kill. |
| `teammates.rs:88` `*` to `/` in the persona score of `seeds` | New test `mut_82_a_persona_link_gives_the_link_strength_times_half_to_the_skill`. |
| `teammates.rs:88` `*` to `+`, same expression | Same test. |
| `teammates.rs:248` `+=` to `-=` for the specificity of `teammate_hit` | New test `mut_84_a_query_that_holds_the_phrase_of_a_teammate_name_adds_its_phrase_score`. |
| `teammates.rs:312` `names_the_work` | The function no longer exists. Commit `375d2e42e` replaced it with `identity_share`. Its `/` to `*` mutant is equivalent (below). |
| `teammates.rs:326` `*` in `floor` | The code no longer exists. Commit `375d2e42e` replaced it with `fits` and `floor` in `start_together`. The mutants of those lines are caught: `fit > 0.0` to `>=` is killed by the 3 `start_together_rank::start_together_meets_the_floor_*` tests, and no other mutant of the function is missed. |

Mutants that the last run found beyond the 9, and what happened to each:

| Mutant | Result |
| --- | --- |
| `score.rs` `text_match`, `*` to `/` and `/` to `*` in `held += rarity * hit.words / unit.words.len()` (2 mutants) | New test `mut_81_a_phrase_synonym_that_the_skill_holds_whole_scores_half_of_the_word_itself`. |
| `score.rs` `text_match`, guard `asked > 0.0` | Code deleted. `text_match` runs only for a touched skill, which has 1 unit with a rarity above 0, so `asked` is above 0. |
| `teammates.rs` `link_uses`, delete the field `persona: 0.0` | Code deleted. `add_scaled` no longer reads persona, so the zeroing cannot change an output. |
| `teammates.rs` `seeds`, `link_weight * PERSONA_SCALE` mutants | New test `mut_82_…`, above. |
| `teammates.rs` `teammate_hit`, specificity `+=` | New test `mut_84_…`, above. |
| `teammates.rs` `start_together`, `fit > 0.0` to `>=` | Caught by the 3 `start_together_rank::start_together_meets_the_floor_*` tests. |
| `index.rs` `Cue::holds`, `==` to `!=` | New test `mut_80_a_synonym_finds_a_skill_whose_only_cue_for_it_is_its_1_word_id`. |
| `index.rs` `Cue::holds_term`, delete the `[word]` arm | New test `mut_80_a_synonym_with_a_hyphen_finds_the_skill_whose_id_is_that_word`. |
| `index.rs` `Corpus::rarity`, `+` to `*` | Caught by `start_together_rank` and `skill_search_rank` rank tests. |
| `tokenize.rs` `Query::holds_all` (4 mutants) and `Language::words_of` (6 mutants) | New tests `mut_85_a_ticket_keyword_link_that_the_query_holds_ranks_above_an_unconditional_link`, `mut_85_an_event_link_that_the_query_holds_ranks_above_an_unconditional_link` and `mut_85_a_ticket_keyword_link_that_the_query_does_not_hold_ranks_below_an_unconditional_link`. The earlier full suite run caught some of these only through `messaging::channel::tests::arc_30_concurrent_senders_each_produce_one_whole_line` and `taskledger::watchdog::tests::in_03_idle_for_9_min_59_s_is_not_nudged`, which fail under load. |
| `index.rs` `Cue::holds` replaced by `true` | Equivalent (below). |
| `index.rs` `condition_words`, 7 return values | Equivalent (below). |
| `teammates.rs` `identity_share`, `/` to `*` | Equivalent (below). |

Not run: `skill_graph/gaps.rs`, `graph.rs`, `loader.rs` and `mod.rs`.

Equivalent mutants:

- `graph.rs`, `policy_type` (MUT-44d): the `Available` arm returns `None`. A type there is equivalent, because `plan.activated` never holds `Available`.
- `search/propagate.rs:149:41`, `<` to `<=` in `add_prerequisites`: the guard at line 154 still blocks every push.
- `search/index.rs:88`, `Cue::holds` replaced by `true`: the only caller is the `[word]` arm of `Cue::holds_term`, which `Doc::cues_holding` calls on the cues of `Doc::holders(first)`. `cue_lookup` builds those postings from `term_ids` and `phrase_ids`, so each cue that `holders` returns for a word has that word in its terms. The words of a phrase are always in the terms. `holds` is never called for a word that its cue lacks.
- `search/index.rs:148`, `condition_words`, all 7 return values (empty map, and maps with the key `""` or `xyzzy`): the map is a cache for `Language::words_of`, and the real map holds `folder.words(text)` for each condition text. `words_of` uses the map only for a text that is a key, and falls back to `folder.words(text)` for any other text. A condition text is a non-empty ticket keyword or event name of a link, and no link has the text `xyzzy`, so each replaced map misses on every lookup and the fallback returns what the real cache holds. The output is the same and only the work done per query changes.
- `search/teammates.rs:284`, `identity_share`, `/` to `*`: the divisor `query.ids.words.len().max(1)` has the same value for every teammate of a query. The change multiplies every share by `L * L` where `L` is that value, so every fit of `start_together` (`score * share^0.7`) is multiplied by the same positive constant `(L * L)^0.7`. The sort of the fits, the filter `fit > 0.0` and the test `fit >= 0.6 * first` have the same result for every positive constant factor, in exact arithmetic. `identity_share` has no other caller.

Timeout: `search/propagate.rs:158:12`, `at += 1` to `at *= 1`: the loop never ends.

Runs: 2026-12-11 to 2026-12-13, `cargo-mutants 27.1.0`.

### 7.11 Search mutants that the filtered runs missed

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-80 | A synonym finds a skill whose id is a member of the synonym group, for a 1 word id and for a hyphenated id. | In `Cue::holds` (`horch-core/src/skill_graph/search/index.rs`), replace `==` with `!=`. Then delete the `[word]` arm of `Cue::holds_term`. | `mut_80_a_synonym_finds_a_skill_whose_only_cue_for_it_is_its_1_word_id` kills the first run. `mut_80_a_synonym_with_a_hyphen_finds_the_skill_whose_id_is_that_word` kills the second run. |
| MUT-81 | A phrase synonym that a skill holds whole scores half of the word that it stands for. | In `text_match` (`search/score.rs`), replace `*` with `/` in `held += rarity * hit.words / unit.words.len()`. Then replace `/` with `*`. | `mut_81_a_phrase_synonym_that_the_skill_holds_whole_scores_half_of_the_word_itself` kills both. |
| MUT-82 | A persona link gives the skill the link strength times `PERSONA_SCALE` (0.5, ADR 0211). | In `seeds` (`search/teammates.rs`), replace `*` in `link_weight * PERSONA_SCALE` with `/`. Then with `+`. | `mut_82_a_persona_link_gives_the_link_strength_times_half_to_the_skill` kills both. It reads the persona score of 3 skills with 3 link strengths. |
| MUT-83 | When a teammate names a skill twice, the persona link is the stronger link. | In `strongest_link_ids`, replace `>=` with `<`. | `mut_83_the_persona_link_of_a_skill_that_it_names_twice_is_the_stronger_one` kills it. |
| MUT-84 | A query that holds the phrase of a teammate name adds the phrase score to the specificity of that teammate. | In `teammate_hit`, replace `+=` with `-=` in `components.specificity += TEAMMATE_TEXT_WEIGHT * text.phrases`. | `mut_84_a_query_that_holds_the_phrase_of_a_teammate_name_adds_its_phrase_score` kills it. |
| MUT-85 | A teammate link with a ticket keyword or event condition that the query holds ranks above an unconditional link, and below it when the query does not hold the condition. | In `Query::holds_all` (`search/tokenize.rs`), return `false`. Then return `true`, replace `&&` with `\|\|` and delete the `!`. Then replace the return value of `Language::words_of` with an empty or a wrong word list. | The 3 `mut_85_…` tests in `tests/skill_graph/mutant_misses.rs` kill all 10 runs. |
| MUT-86 | A file glob link gives no project score when no project file matches the glob. | In `project_glob` (`search/teammates.rs`), replace the guard `facts.has_match(glob)` with `true`. | `mut_86_a_file_glob_link_gives_no_project_score_when_no_project_file_matches_it` kills it. |
