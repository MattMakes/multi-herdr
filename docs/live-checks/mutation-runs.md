# Live check: whole-file mutation runs of the skill graph

The results of `just mutants` on the files of `.cargo/mutants.toml`. Section 4 of
[mutation-tests.md](../specs/mutation-tests.md) has the command and the limits of the tool.
The requirements are in the files of `docs/specs/mutation-tests/`.

## 2026-12-11 to 2026-12-13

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
