# Mutation area: Findability

The rules of section 2 of [mutation-tests.md](../mutation-tests.md) apply to every row.
Paths are relative to `crates/`.

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-36 | A skill that is valid and linked but not findable fails the check. | In `findability` (`horch-core/src/skill_graph/validate.rs`), return no results. Then set `SKILL_TRIGGER_RANK` (`search/findability.rs`) to the top 10. | `mut_36_a_skill_whose_trigger_only_it_holds_passes` and `mut_36_a_valid_linked_skill_whose_trigger_5_others_hold_fails_with_its_query_and_rank` kill the 1st run. The 2nd test kills the 2nd run: 5 skills hold the trigger in their id, trigger and description, so the skill ranks 6th. |
| MUT-37 | A built-in miss is a problem. A user-origin miss is a warning and a `not_findable` gap row. | In `FindabilityOutcome::of` (`validate.rs`), swap the 2 outcomes of a miss. | `mut_37_a_builtin_miss_is_a_problem_and_a_user_miss_is_a_warning_with_a_gap_row` kills it. |
| MUT-38 | Search finds every bundled skill and every built-in teammate by its own cues. There is no list of exceptions. | Set `SKILL_TRIGGER_RANK` (`horch-core/src/skill_graph/search/findability.rs`) to 1. | `mut_38_search_finds_every_bundled_skill_and_builtin_teammate_by_its_own_cues` kills it. The row had a baseline of known misses before. The list became empty, and it is deleted. |
| MUT-42 | A skill that no eligible, offered, non-generic teammate with a strong or weak link reaches fails the orchestrator side, and a teammate fails when a gating link does not return it. | In `Finder::skill` (`search/findability.rs`), skip the orchestrator side. Then, in `Finder::teammate`, skip the gating links. | `mut_42_a_skill_that_no_eligible_teammate_reaches_fails_the_orchestrator_side` and `mut_42_a_skill_linked_only_by_a_hidden_teammate_names_the_missing_link` kill the 1st run. `mut_42_a_teammate_fails_when_a_gating_link_does_not_return_it` kills the 2nd. `mut_42_an_orchestrator_only_skill_is_exempt_from_the_orchestrator_side` fails when the exemption is removed. |
| MUT-43 | The teammate scaffold prints the check command for the new name. | In `new` (`horch/src/cmd/teammatescmd.rs`), print nothing after the file is written. | `mut_43_the_teammate_scaffold_prints_the_check_command_for_the_new_name` kills it. |
