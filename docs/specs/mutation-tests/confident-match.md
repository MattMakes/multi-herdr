# Mutation area: Confident match

The rules of section 2 of [mutation-tests.md](../mutation-tests.md) apply to every row.
Paths are relative to `crates/`.

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-34 | A confident match needs 2 matched words, 1 of them in the id, a trigger or a topic trigger, a text score of at least 1.25 times each later hit and 0.6 of the first hit, and a place in the top 5 for the title and the goal. | In `is_confident` (`horch-core/src/skill_graph/search/load_first.rs`), remove `matched >= MIN_MATCHED_WORDS`. Then remove `key_match`. Then remove the ratio over the later hits. In `confident_matches`, remove `by_both.contains(id)`. Then give `is_confident` only the next hit. Then set `MIN_SHARE_OF_FIRST_HIT` to 0. | `mut_34_a_confident_match_needs_2_matched_words`, `mut_34_a_confident_match_needs_a_word_in_the_id_or_a_trigger`, `mut_34_a_confident_match_needs_a_margin_over_the_next_hit` and `mut_34_a_confident_match_needs_a_place_in_the_top_5_for_the_title_and_the_goal` kill the first 4 runs. `a_link_to_a_weak_hit_does_not_make_1_of_2_equal_matches_confident` kills the 5th. `load_first_drops_a_match_far_weaker_than_the_first` kills the 6th. |
| MUT-35 | `LOAD FIRST` is the same with 20 unrelated skills added. | In `confident_matches`, put a fixed score cut-off back: a text score of at least 10, a lexical score of at least 8 and a margin of 7 over the next hit. | `mut_35_load_first_is_the_same_with_20_unrelated_skills_added` kills it: without the 20 skills the fixed cut-off names nothing. |
| MUT-71 | When the claim has a persona and the hit has no link to it, a confident match needs 2 matched words in the id, a trigger or a topic trigger. | In `is_backed` (`horch-core/src/skill_graph/search/load_first.rs`), return true. Then drop the link condition. | `mut_71_an_unlinked_match_needs_2_words_in_the_id_or_a_trigger` kills both runs. |
