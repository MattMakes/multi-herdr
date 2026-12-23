# Mutation area: Search mutants that the filtered runs missed

The rules of section 2 of [mutation-tests.md](../mutation-tests.md) apply to every row.
Paths are relative to `crates/`.

| ID | Requirement | Mutation | Notes |
| --- | --- | --- | --- |
| MUT-80 | A synonym finds a skill whose id is a member of the synonym group, for a 1 word id and for a hyphenated id. | In `Cue::holds` (`horch-core/src/skill_graph/search/index.rs`), replace `==` with `!=`. Then delete the `[word]` arm of `Cue::holds_term`. | `mut_80_a_synonym_finds_a_skill_whose_only_cue_for_it_is_its_1_word_id` kills the first run. `mut_80_a_synonym_with_a_hyphen_finds_the_skill_whose_id_is_that_word` kills the second run. |
| MUT-81 | A phrase synonym that a skill holds whole scores half of the word that it stands for. | In `text_match` (`search/score.rs`), replace `*` with `/` in `held += rarity * hit.words / unit.words.len()`. Then replace `/` with `*`. | `mut_81_a_phrase_synonym_that_the_skill_holds_whole_scores_half_of_the_word_itself` kills both. |
| MUT-82 | A persona link gives the skill the link strength times `PERSONA_SCALE` (0.5, ADR 0211). | In `seeds` (`search/teammates.rs`), replace `*` in `link_weight * PERSONA_SCALE` with `/`. Then with `+`. | `mut_82_a_persona_link_gives_the_link_strength_times_half_to_the_skill` kills both. It reads the persona score of 3 skills with 3 link strengths. |
| MUT-83 | When a teammate names a skill twice, the persona link is the stronger link. | In `strongest_link_ids`, replace `>=` with `<`. | `mut_83_the_persona_link_of_a_skill_that_it_names_twice_is_the_stronger_one` kills it. |
| MUT-84 | A query that holds the phrase of a teammate name adds the phrase score to the specificity of that teammate. | In `teammate_hit`, replace `+=` with `-=` in `components.specificity += TEAMMATE_TEXT_WEIGHT * text.phrases`. | `mut_84_a_query_that_holds_the_phrase_of_a_teammate_name_adds_its_phrase_score` kills it. |
| MUT-85 | A teammate link with a ticket keyword or event condition that the query holds ranks above an unconditional link, and below it when the query does not hold the condition. | In `Query::holds_all` (`search/tokenize.rs`), return `false`. Then return `true`, replace `&&` with `\|\|` and delete the `!`. Then replace the return value of `Language::words_of` with an empty or a wrong word list. | The 3 `mut_85_…` tests in `tests/skill_graph/mutant_misses.rs` kill all 10 runs. |
| MUT-86 | A file glob link gives no project score when no project file matches the glob. | In `project_glob` (`search/teammates.rs`), replace the guard `facts.has_match(glob)` with `true`. | `mut_86_a_file_glob_link_gives_no_project_score_when_no_project_file_matches_it` kills it. |
