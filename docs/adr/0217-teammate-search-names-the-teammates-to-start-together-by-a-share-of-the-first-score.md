# Teammate search names the teammates to start together by a share of the first score

An orchestrator often finds more than 1 teammate and more than 1 skill that
fit the work. `horch teammates search` names a set of candidates to start
together. The orchestrator selects from it: it starts each candidate for
which it can name a part of the work, and it starts them in parallel when 2
or more have a part.

- **In the set:** a teammate whose class is `eligible` and whose score is
  `START_TOGETHER_SHARE` (0.6) or more of the score of the first eligible
  teammate, in rank order.
- **The teammate names the work:** its name or its `brief_description` holds
  1 or more words of the query (`START_TOGETHER_IDENTITY_WORDS`). The share
  floor still reads the score of the first eligible teammate.
- **Never in the set:** a `related` teammate and a generic fallback.
- **1 teammate for 1 job:** when 2 eligible teammates have the same non-empty
  set of gating skill links (`expects`, `in_phase`, and `conditional` links
  whose `when` matches), only the one with the higher score is in the set.
  2 teammates with no gating link are not the same job: they are eligible by
  their names or `brief_description`, which the graph does not compare.
- **At most `START_TOGETHER_LIMIT` (4) teammates.**
- **The set comes from the printed list,** after `--limit`. Each teammate of
  the set has its line and its reason.
- **Skills to name:** the skill hits that the `LOAD FIRST` rule of
  `load_first.rs` calls confident for the query. The search calls that rule
  and holds no copy of it. The limit of 3 `LOAD FIRST` skills for 1 ticket
  does not change.

The text output prints the set after the teammates under the heading
`Candidates to start together`, and a closing line only for 2 or more: start
each candidate for which you can name its part of the work. The JSON output adds `start_together`, a list of names. `horch
skills search` does not change.

## Why a share and not a fixed score

A score depends on the size of the corpus and the length of the query. A fixed
cut-off changes its meaning each time a skill or a teammate is added. A share
of the first eligible score reads only the query at hand, as the confident
match rule does ([ADR 0212](0212-the-confident-match-rule-is-relative-to-the-next-hit.md)).

## Why 1 teammate for 1 job

Near-duplicate agents on the same work make the results worse. The graph
holds the facts that show a duplicate: 2 teammates whose gating links are the
same do the same job.

## Why the share is 0.6 and the teammate must name the work

`crates/horch-core/tests/fixtures/skill_search/start_together.tsv` holds 30
queries, each labelled with the teammates that fit before any search ran: 15
`tune` and 15 `holdout`. The search runs with the bundled corpus and no
project, so every offered teammate is a candidate. Precision is the share of
named teammates that fit. The rule was selected on `tune` only: the highest
precision that keeps a teammate that fits in the set for 12 of 15 rows.

| share | no condition | top 5 skill link | name or brief | both |
|---|---|---|---|---|
| 0.6 | 0.32, 11 | 0.33, 10 | **0.50, 12** | 0.58, 11 |
| 0.7 | 0.33, 10 | 0.33, 9 | 0.58, 11 | 0.56, 10 |
| 0.8 | 0.45, 10 | 0.45, 9 | 0.69, 11 | 0.67, 10 |
| 0.9 | 0.56, 10 | 0.53, 9 | 0.83, 10 | 0.82, 9 |

Each cell is the `tune` precision and the rows with a teammate that fits.
"Top 5 skill link" keeps a teammate with a gating link to 1 of the 5 first
skill hits. It drops teammates that are eligible by name only, such as
`audio-reviewer`, and it gains no precision. "Name or brief" is the rule
above. The misses showed its cause: the wrong teammates entered on persona
text and on links that many teammates share (`handoff`, `document`,
`godot-library`, `ui-taste`).

Only share 0.6 with "name or brief" keeps 12 of 15. On `holdout` it gives
precision 0.34 and 9 of 15 rows. `start_together_rank.rs` holds the floors:
0.50 and 12 on `tune`, 0.30 and 9 on `holdout`. No rule reaches precision 0.7
on both splits. Most wrong teammates come from a wrong first teammate or from
a family of teammates that share the query words (4 `godot-*` teammates for a
Godot performance query). A rule over the set cannot fix the ranking.

## Consequences

- **The search proposes and does not decide.** `horch ledger plan-workers`
  and `horch route` still decide how many workers start and on which model
  ([ADR 0211](0211-teammate-eligibility-reads-roster-facts-only-and-never-quota.md)).
- **The set is a list of candidates, not a list to start without a check.**
  About 1 candidate in 2 fits on `tune` (0.50) and 1 in 3 on `holdout`
  (0.34). The orchestrator reads the `brief_description` of each candidate
  and names the part of the work that it does. It starts each candidate that
  has a part and no candidate without one.
- **The orchestrator writes 1 ticket for each part,** each with its own `Own`
  list, starts them at the same time, and never gives 2 teammates the same
  ticket.
