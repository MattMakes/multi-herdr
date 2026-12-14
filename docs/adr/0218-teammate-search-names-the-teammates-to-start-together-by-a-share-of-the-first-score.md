# Teammate search names the teammates to start together by a share of the first score

An orchestrator often finds more than 1 teammate and more than 1 skill that
fit the work. `horch teammates search` names a set of candidates to start
together. The orchestrator selects from it: it starts each candidate for
which it can name a part of the work, and it starts them in parallel when 2
or more have a part.

- **The fit of a teammate** is its score times the share of the query that its
  name and its `brief_description` hold, to the power `QUERY_SHARE_EXPONENT`
  (0.7). The share is a plain count of words. A teammate whose name and `brief_description` hold no word of the
  query has the fit 0.
- **In the set:** a teammate whose class is `eligible` and whose fit is
  `START_TOGETHER_SHARE` (0.6) or more of the best fit, best fit first.
- **Never in the set:** a `related` teammate and a generic fallback.
- **1 teammate for 1 job:** when 2 eligible teammates have the same non-empty
  set of gating skill links (`expects`, `in_phase`, and `conditional` links
  whose `when` matches), only the one with the better fit is in the set.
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
of the best fit reads only the query at hand, as the confident
match rule does ([ADR 0213](0213-the-confident-match-rule-is-relative-to-the-next-hit.md)).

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
precision 0.34 and 9 of 15 rows. No rule reaches precision 0.7
on both splits. Most wrong teammates come from a wrong first teammate or from
a family of teammates that share the query words (4 `godot-*` teammates for a
Godot performance query). A rule over the set cannot fix the ranking.

## Why the fit and not the score with a condition of 1 word

The table above is the first version of the rule: a condition of 1 word in the
name or brief, and a share of the score. 1 common word passed that condition,
and the best score often came from a teammate with a long persona text. The fit
replaces the condition and needs no parameter of its own. `start_together.tsv`
now has 15 more labelled rows, the set `added`, from real ticket titles. They
are harder than the first 15, so they have their own floor.

| rows | before | now |
|---|---|---|
| `tune`, 15 | 13 of 26 (0.50), 12 rows with a fit | 15 of 19 (0.79), 13 rows |
| `added`, 15 | 5 of 32 (0.16), 5 rows | 6 of 25 (0.24), 5 rows |
| `holdout`, 15 | 10 of 27 (0.37), 9 rows | 9 of 17 (0.53), 8 rows |

The "before" column is the bundled corpus on the day of this change, and the
"now" column also holds the new ranking of
[ADR 0211](0211-search-ranks-with-bm25-in-memory-and-commits-no-index.md). With
that ranking and the old condition, `tune` gives 16 of 25 (0.64) with 13 rows
and `added` gives 7 of 32 (0.22) with 5 rows. So on the tuning rows the fit
raises the precision and loses no row with a fit. On all 45 rows the precision
rises from 28 of 85 (0.33) to 30 of 61 (0.49), and 26 rows have a fit before
and now. A `START_TOGETHER_SHARE` of 0.7 or 0.8 loses 1 `tune` row with a fit,
so 0.6 stays. The misses of the `added` rows name no word of the teammate that
fits ("Add a creative flag to the teammate schema" fits `sonnet-feature`). The
title of such a ticket names the thing that changes and not the kind of work,
and no cue of the graph connects the 2.

**1 floor was lowered.** Held-out fit present fell from 9 to 8 of 15 rows, and
its floor was lowered from 9 to 8 by an orchestrator decision on 2026-12-13.
The precision on the same rows rose from 10 of 27 (0.37) to 9 of 17 (0.53). The
rule was not changed, because a change that a held-out result causes makes the
held-out set a tuning set, and 1 row of 15 is inside the noise of that set.

`start_together_rank.rs` holds the floors (precision, rows with a fit): 0.78 and
13 on `tune`, 0.24 and 5 on `added`, 0.52 and 8 on `holdout`, and 0.49 and 26 on
all 45 rows. The last one stops a later change that trades fit for precision.

## Consequences

- **The search proposes and does not decide.** `horch ledger plan-workers`
  and `horch route` still decide how many workers start and on which model
  ([ADR 0212](0212-teammate-eligibility-reads-roster-facts-only-and-never-quota.md)).
- **The set is a list of candidates, not a list to start without a check.**
  On the `added` rows, from real ticket titles, about 1 candidate in 4 fits. The orchestrator reads the `brief_description` of each candidate
  and names the part of the work that it does. It starts each candidate that
  has a part and no candidate without one.
- **The orchestrator briefing tells the orchestrator to put the kind of work
  and the technology in the query,** because a title that names only the thing
  that changes finds fewer teammates that fit.
- **The orchestrator writes 1 ticket for each part,** each with its own `Own`
  list, starts them at the same time, and never gives 2 teammates the same
  ticket.
