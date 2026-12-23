# Mutation area: BM25 ranking

The rules of section 2 of [mutation-tests.md](../mutation-tests.md) apply to every row.
Paths are relative to `crates/`.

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
