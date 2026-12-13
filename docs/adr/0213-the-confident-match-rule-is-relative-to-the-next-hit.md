# The confident-match rule is relative to the other hits, not a fixed score

`horch ledger claim` puts the ticket's own `**Skills:**` first on the
`LOAD FIRST` line, then adds confident matches up to 3 skills in all. The rule
is in `crates/horch-core/src/skill_graph/search/load_first.rs`.

A skill from the search of the ticket title is a confident match when all of
these hold:

- it matches at least `MIN_MATCHED_WORDS` (2) distinct query words, with
  synonym matches counted;
- at least 1 matched word is in its id, a trigger phrase or a topic trigger;
- its text score is at least `MIN_RATIO_OVER_LATER_HITS` (1.25) times the
  strongest text score of all hits below it;
- its text score is at least `MIN_SHARE_OF_FIRST_HIT` (0.6) of the text score of
  the first hit;
- it is in the top `FULL_TEXT_PLACES` (10) for the title plus the ticket text;
- the persona of the claim has a link to it, or 2 of its matched words are in
  its id, a trigger phrase or a topic trigger.

Matches are taken from the top until 1 fails. A skill that the title names as
its subject is skipped.

The old rule used 3 fixed numbers: a text score of 1.8, raw evidence of 4.0
and a margin of 0.5. A score depends on the number of skills in the catalog,
and the operator's own skills change that number on each machine. With a
fixed cut-off, extra skills could silence `LOAD FIRST`. A ratio to the other
hits does not depend on the size of the catalog.

## Why all later hits and not only the next one

Hits are in order of the total score, which holds the graph and the project
parts. The ratio reads the text score alone. A link can put a weak text match
on the place below a hit, and the rule then compared the hit with that weak
match and not with the strong one further down. The true links from
`app-recreate` to `skill-intake` did this: they put `skill-intake` in
`LOAD FIRST` for unrelated tickets, and the links were removed to hide it. With
the new rule the links are back and no `LOAD FIRST` line of the `tune` titles
changes. On those titles the rule moved the precision from 24 of 40 (0.60) to
20 of 29 (0.69) when it was tried alone.

## Parameters

- **`MIN_RATIO_OVER_LATER_HITS` = 1.25.** A starting value, set on the golden
  query set and the `LOAD FIRST` tests. A lead of a quarter separates a clear
  first hit from a near tie.
- **`MIN_SHARE_OF_FIRST_HIT` = 0.6.** A second or third match far weaker than
  the first was most often wrong. On the `tune` titles it moved the precision
  from 20 of 29 to 20 of 27 and lost no right name. 0.7 gives 20 of 25, but it
  drops `security-review` from a title about a review of an FFI boundary.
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
