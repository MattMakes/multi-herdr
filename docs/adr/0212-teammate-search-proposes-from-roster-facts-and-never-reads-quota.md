# Teammate search proposes from roster facts and never reads quota

`horch teammates search` gives each offered teammate 1 class, `eligible` or
`related`. The class reads only the roster, the skill graph and the facts of
the project: `offered`, `offer_when`, the links of the teammate and the text
of the query. A teammate is `eligible` by a strong link to a skill that
matches the query, or by a name or `brief_description` that holds enough words
of the query. 1 matched word is not enough, because a short
`brief_description` matches 1 query word by chance too often. The class never
reads quota, pool headroom or harness health. `horch route <teammate>` stays
the 1 place for that decision. A ranking that mixed quota into the score would
change from hour to hour, and the orchestrator could not tell a weak match
from a tight pool. Keeping the 2 decisions apart lets each be read and tested
alone.

The search also names a set of candidates to start together, because an
orchestrator often finds more than 1 teammate that fits the work. A teammate
is in the set when it is `eligible` and its fit is a set share of the best
fit. The fit is its score times the share of the query that its name and its
`brief_description` hold, so a teammate that does not name the work has the
fit 0. The first version asked for 1 query word in the name or the brief and
took a share of the score. 1 common word passed that condition, and the best
score often came from a teammate with a long persona text. The cut-off is a
share and not a fixed score for the reason of
[ADR 0211](0211-search-ranks-with-bm25-in-memory-and-commits-no-index.md): a
fixed score changes its meaning each time a skill or a teammate is added. When
2 eligible teammates have the same non-empty set of gating skill links, only
the one with the better fit is in the set. Near-duplicate agents on the same
work make the results worse, and equal gating links are the fact in the graph
that shows the same job.

## Consequences

- **The search proposes and does not decide.** The orchestrator runs
  `horch teammates search` to name the persona, and `horch ledger
  plan-workers` and `horch route` still decide how many workers start and on
  which model.
- **The set is a list of candidates, not a list to start without a check.**
  On labelled rows from real ticket titles
  (`tests/fixtures/skill_search/start_together.tsv`) about 1 candidate in 4
  fits, and no rule over the set reached a high precision on every split: most
  wrong candidates come from a wrong first teammate or from a family of
  teammates that share the query words. The orchestrator reads the
  `brief_description` of each candidate, starts each one for which it can name
  a part of the work, and starts none without a part.
- **The orchestrator writes 1 ticket for each part,** each with its own `Own`
  list, and never gives 2 teammates the same ticket.
- **The orchestrator briefing says to put the kind of work and the technology
  in the query.** A title that names only the thing that changes finds fewer
  teammates that fit, because no cue of the graph connects the 2.
- **A generic teammate has no class and is never in the set.** It can take any
  ticket, so the search lists the best few as `fallbacks`. A teammate whose
  `brief_description` names a model and an effort, not a domain, is
  `generic: true`.
- **A teammate that is not offered is left out, with 1 line that counts
  them:** `offered: false`, or `offer_when` matches nothing in the project.
- **A `related` teammate is never in the set.** It scored only through weak
  links, an unmatched `conditional` link or persona text.
- **The skills that the search names with the set come from the `LOAD FIRST`
  rule.** The search calls that rule and holds no copy of it.
- **`horch skills search` ranks every teammate, leaves none out for its class
  and gives no class.**
