# The confident-match rule is relative to the next hit, not a fixed score

`horch ledger claim` puts the ticket's own `**Skills:**` first on the
`LOAD FIRST` line, then adds confident matches up to 3 skills in all. The rule
is in `crates/horch-core/src/skill_graph/search/load_first.rs`.

A skill from the search of the ticket title is a confident match when all of
these hold:

- it matches at least `MIN_MATCHED_WORDS` (2) distinct query words, with
  synonym matches counted;
- at least 1 matched word is in its id, a trigger phrase or a topic trigger;
- its text score is at least `MIN_RATIO_OVER_NEXT_HIT` (1.25) times the text
  score of the next hit;
- it is in the top `FULL_TEXT_PLACES` (10) for the title plus the ticket text;
- the persona of the claim has a link to it, or 2 of its matched words are in
  its id, a trigger phrase or a topic trigger.

Matches are taken from the top until 1 fails. A skill that the title names as
its subject is skipped.

The old rule used 3 fixed numbers: a text score of 1.8, raw evidence of 4.0
and a margin of 0.5. A score depends on the number of skills in the catalog,
and the operator's own skills change that number on each machine. With a
fixed cut-off, extra skills could silence `LOAD FIRST`. A ratio to the next
hit does not depend on the size of the catalog.

## Parameters

- **`MIN_RATIO_OVER_NEXT_HIT` = 1.25.** A starting value, set on the golden
  query set and the `LOAD FIRST` tests. A lead of a quarter separates a clear
  first hit from a near tie.
- **`MIN_MATCHED_WORDS` = 2.** 1 matched word is too often a chance hit.
- **`FULL_TEXT_PLACES` = 10 and `LOAD_FIRST_MAX` = 3.** Kept from the old
  rule. The full ticket text must agree with the title, and a worker loads at
  most 3 skills before work.
- **The persona-link condition.** A skill outside the persona's links needs
  stronger evidence, so a wrong skill does not cost the worker context.

## Consequences

- **`LOAD FIRST` is the same with unrelated skills added.** A test adds 20
  unrelated skills and expects the same line.
- **A failed search is not an empty list.** It returns `LoadFirstError`, and
  the claim prints its reason on 1 line beside the ticket's own skills.
