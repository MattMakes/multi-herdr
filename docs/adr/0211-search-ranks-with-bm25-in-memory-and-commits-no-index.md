# Search ranks with BM25 in memory and commits no index

`horch skills search`, `horch teammates search` and the `LOAD FIRST` line of
`horch ledger claim` rank with BM25F, written in `skill_graph::search`. horch
builds the index from the teammate files, the skill catalog and the logic
graphs on each call, once per process. It writes no index file, no cache and
no derived file in git, and search uses no model, no network and no new crate.
The old ranking counted a query word once per skill, whatever the size of the
skill, so a long skill held more of any query by chance. BM25 saturates the
count of a word and normalizes by length, so a short skill that matches
exactly ranks first. Skills and teammates are 2 corpora with their own
statistics, because a word that is rare among skills can be common among
teammates.

Every parameter has a name in
`crates/horch-core/src/skill_graph/search/params.rs` or in the file of its
rule. The values are starting points, and the labelled query sets in
`crates/horch-core/tests/fixtures/skill_search/` decide a change. A `tune` row
guides a change. A holdout row reports a number and never guides one: when a
holdout floor fails, the operator sets the floor to the result, because a
change that a held-out result causes makes the held-out set a tuning set. The
cue text of the skills was fixed before any rule was tuned, because a missing
cue explained more misses than every rule together.

No cut-off is a fixed score. A score depends on the number of skills in the
catalog, and the operator's own skills change that number on each machine, so
with the old fixed cut-offs extra skills could silence `LOAD FIRST`. A skill
from the search of the ticket title is a confident match
(`search/load_first.rs`) only by measures that are relative to the other hits:
a share of the text score of the first hit, and a ratio over the strongest
text score of all hits below it. The ratio reads all later hits and not only
the next one, because hits are in order of the total score and a link can put
a weak text match on the place below a hit. The true links from `app-recreate`
to `skill-intake` did this and put `skill-intake` in `LOAD FIRST` for
unrelated tickets, and the links had been removed to hide it. The match must
also be in the top 5 for the title plus the goal. The full ticket text was the
old second view, but its standard sentences match skills too, and those took the
places of fitting skills. With the shorter text, 10 places let weak matches
through, and 3 places lost a fitting one. A skill outside
the links of the persona needs stronger evidence, so a wrong skill does not
cost the worker context.

The query is shaped, and the index holds each document's own words. Synonyms
(`skill_graph/synonyms.yaml`, compiled into the binary) expand the query only,
so the author's word is never replaced, and a match through a synonym counts
at a discount, because the author's own word is stronger evidence. A word
ending folds only when the result is a word that the corpus itself holds and
the stem keeps a minimum length. A ticket file adds only its `# Title` and its
`## Goal` section to the query: the field block and the format words
outweighed the work, and the named persona matched itself. A skill is damped
when the query does not name its `category`, but only for a category that
names a separate field (an engine, a tool, a platform, a medium, a practice
that is not code). A ticket for such a field names it. The categories of
general software work (`UNDAMPED_CATEGORIES`) are never damped, because a
ticket names that work by what it does and almost never by the category word,
so damping punished the skills a ticket needs.

## Consequences

- **An edited teammate or logic graph is searchable on the next command.** A
  branch switch never leaves a stale index.
- **A tuning change is 1 diff in the parameters.** A parameter whose removal
  changes no golden query and no test is deleted.
- **The list of undamped categories follows from what each category means,**
  not from which benchmark rows pass. A new category goes in the list only
  when it names general software work. The project boost and the damping are
  independent.
- **A skill with no `category` falls back to its id prefix as its domain**
  (`DOMAIN_MIN_SKILLS`). The fallback goes when no skill is without a
  category.
- **The score of a skill is scaled by the share of the query that it holds.**
  Without it, 1 rare word in a long skill outranks a skill that explains most
  of the title.
- **Every link type has a named weight, with no catch-all arm,** so a new type
  does not compile until it has a weight. A `blocks` link gives nothing.
- **A link that lists a `phase` or `always` has no condition.** The phase is a
  fact about the teammate, not a word of the query. Before this rule the word
  "validation" in a title tripled the links of a reviewer whose links list
  `phase: validation`.
- **A teammate takes the largest project part of its used links, not their
  sum.** With the sum, every teammate of a stack led every ticket of that
  stack.
- **The `**Kind:**` of a ticket filters teammates by `phase`.** A teammate
  with no phase always stays.
- **A prerequisite gets the full score of the skill that depends on it, and
  gives only a part back.** A prerequisite is needed. The skill that builds on
  it is only near the topic.
- **A document that holds both the query word and its synonym is not counted
  twice.** The larger score counts, not the sum.
- **The minimum stem length is a rule, not a list.** The corpus holds single
  letters, so without it "red" became "r" and a title about a red gate matched
  each text with the word "r". The `fold_exceptions` list names only pairs
  that pass both tests and are still wrong.
- **A synonym is added by editing 1 YAML file,** which `horch skills graph
  check` validates. Synonyms come from the bundled file only. The reason of a
  hit names the synonym, so a surprising hit is explained.
- **A query keeps a hyphenated word whole, and documents index its parts as
  well.** A skill id in a query matches that skill.
- **`LOAD FIRST` is the same with unrelated skills added.** A test adds them
  and expects the same line. The ticket's own `**Skills:**` come first, and
  the line holds at most `LOAD_FIRST_MAX` skills.
- **A failed search is not an empty list.** It returns `LoadFirstError`, and
  the claim prints its reason on 1 line beside the ticket's own skills.
