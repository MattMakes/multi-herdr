# Search ranks with BM25 in memory and commits no index

`horch skills search`, `horch teammates search` and the `LOAD FIRST` line of
`horch ledger claim` rank with BM25F, written in `skill_graph::search`. horch
builds the index from the teammate files, the skill catalog and the logic
graphs on each call, once per process. It writes no index file, no cache and
no derived file in git. Search uses no model, no network and no new crate.

The old ranking counted a query word once per skill, whatever the size of the
skill. Indexed text runs from 22 distinct words to 454, so a long skill held
more of any query by chance. BM25 saturates the count of a word and
normalizes by length, so a short skill that matches exactly ranks first.

Skills and teammates are 2 corpora with their own statistics. A word that is
rare among skills can be common among teammates.

## Parameters

Every parameter has a name in `crates/horch-core/src/skill_graph/search/params.rs`.
The values are starting points. The golden query set
(`crates/horch-core/tests/fixtures/skill_search/golden.tsv`) decides a change.

- **`K1` = 1.2 and `B` = 0.75.** The usual BM25 values. `K1` saturates a word
  that 3 triggers repeat, so repetition helps without flooding. `B` sets how
  much a long skill pays for its length.
- **Skill fields: id 3, trigger phrase 2, topic trigger 2, other text 1.**
  These carry over the cue weights of the old search. An id names the skill,
  and a trigger is text written to be matched. Other text is the description,
  the intent, the `when` text of triggers and steps, and the `ticket_keyword`
  and `event` text of teammate links to the skill.
- **Teammate fields: name 3, `brief_description` 2, link text 1, persona
  text 1.** The persona text is long, so weight 1 and length normalization
  keep it from outranking the description.
- **`TEAMMATE_TEXT_WEIGHT` = 1.0.** A teammate score adds its own text score
  to the contributions of its `TEAMMATE_LINKS` (3) strongest matching links.
- **Link weights: `expects` 1.0, `in_phase` 0.8, `conditional` 0.6,
  `may_use` 0.4, `body_ref` 0.2, `blocks` 0.** A strong link counts more than
  a weak one, and a `blocks` link gives nothing. The match names every link
  type, so a new type does not compile until it has a weight.
- **`WHEN_MATCHED` = 1.5 and `WHEN_UNMATCHED` = 0.5.** A link whose `when`
  matches the request counts more. A link with no condition has the factor 1.0.
  A link that lists a `phase` or `always` has no condition either: the phase is
  a fact about the teammate, not a word of the query. Before this rule the word
  "validation" in a title tripled the links of a reviewer whose links list
  `phase: validation`, and a title without the word halved them.
- **`QUERY_SHARE_EXPONENT` = 0.7.** The text score of a skill is multiplied by
  the share of the query that the skill holds, to this power. The share counts
  each word by its rarity, and a synonym match counts as held. Without it, 1
  rare word in a long skill outranks a skill that explains most of the title.
- **`UNNAMED_DOMAIN_FACTOR` = 0.5 and `DOMAIN_MIN_SKILLS` = 4.** A domain is
  the first part of an id that 4 or more skills share, such as `godot` or
  `blender`. When the query does not name the domain, no link condition of the
  skill matches the project and the persona of the request has no link to the
  skill, the text score of the skill is halved. These
  skills hold many generic words ("build", "scene", "export") and won titles
  that have nothing to do with the domain. ADR 0231 makes the `category` of a
  skill its domain, and keeps this id rule for a skill with no category.
- **`PERSONA_SCALE` = 0.5 and `PROJECT_BOOST` = 5.0.** These were 0.5 and
  0.5 for the old score range. The project boost was set again on the golden
  query set for the BM25 range.
- **`DAMPING` = 0.5.** Graph propagation runs 2 hops, and each hop keeps
  half. Each arc is divided by the out-degree of its source, the graph part
  of a hit is capped at its own seed, and `conflicts_with` subtracts.
  Prerequisites fill free slots with no text match.
- **`REVERSE_DEPENDS_ON` = 0.5.** A `depends_on` edge carries the full score
  from a skill to its prerequisite, and half back from the prerequisite to
  the skill that builds on it. A prerequisite is needed; the skill that
  builds on it is only near the topic.

## What each rule gained

Measured on the 61 `tune` titles of `tickets.tsv`, each rule added to the ones
above it. The cue text of the skills was fixed first, because a missing cue
explained more misses than every rule together.

| step | top 1 / 3 / 5 | `LOAD FIRST` precision | persona top 3 | golden misses |
|---|---|---|---|---|
| before | 14 / 24 / 26 | 11 of 32 | 12 | g03, g04 |
| new cues in 11 skill graphs | 26 / 34 / 38 | 0.55 | not measured | g03 |
| all rules of this record | 28 / 40 / 45 | 20 of 27 | 20 | none |

The last row also holds the folding rule of
[ADR 0214](0214-synonyms-expand-the-query-only-at-a-discount.md) and the
`LOAD FIRST` rule of
[ADR 0213](0213-the-confident-match-rule-is-relative-to-the-next-hit.md).

Values tried and not taken: a share exponent of 0.5 (top 3 is 1 higher, the
`LOAD FIRST` precision is lower) and 1.0 (top 3 falls to 36), a domain factor of
0.3 (5 built-in items are no longer findable), a project boost limited by the
text score, a lower cap on the graph part, and a domain factor on teammates.
None of them gained on the `tune` rows without a loss.

## Consequences

- **An edited teammate or logic graph is searchable on the next command.** A
  branch switch never leaves a stale index.
- **`specificity` keeps its JSON key and holds the phrase bonus.** It is never
  negative now. The 5 score parts still sum to the score.
- **A query keeps a hyphenated word whole, and documents index its parts as
  well.** A skill id in a query matches that skill.
- **A tuning change is 1 diff in `params.rs`.** A parameter whose removal
  changes no golden query and no test is deleted.
