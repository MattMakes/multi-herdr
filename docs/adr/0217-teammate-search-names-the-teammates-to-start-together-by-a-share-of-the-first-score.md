# Teammate search names the teammates to start together by a share of the first score

An orchestrator often finds more than 1 teammate and more than 1 skill that
fit the work. `horch teammates search` names a `start together` set, and the
orchestrator briefing makes more than 1 teammate on the work the default when
the search finds them.

- **In the set:** a teammate whose class is `eligible` and whose score is
  `START_TOGETHER_SHARE` (0.6) or more of the score of the first eligible
  teammate, in rank order.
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

The text output prints the set after the teammates, and a closing line only
for 2 or more. The JSON output adds `start_together`, a list of names. `horch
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

## Consequences

- **The search proposes and does not decide.** `horch ledger plan-workers`
  and `horch route` still decide how many workers start and on which model
  ([ADR 0211](0211-teammate-eligibility-reads-roster-facts-only-and-never-quota.md)).
- **The orchestrator writes 1 ticket for each teammate of the set,** each with
  its own `Own` list, and never gives 2 teammates the same ticket.
