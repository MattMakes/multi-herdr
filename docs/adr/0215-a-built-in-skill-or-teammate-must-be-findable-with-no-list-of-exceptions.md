# A built-in skill or teammate must be findable, with no list of exceptions

A skill or a teammate is findable when search returns it near the top for its
own cues: a skill for each of its first trigger phrases, and a teammate for
its `brief_description` and for the skills of its gating links. The check is
`crates/horch-core/src/skill_graph/search/findability.rs`. It calls the same
search as the commands, so the check and the commands cannot disagree. Before
this check, a skill could pass every other check and never appear in a
worker's results. The recipes are documents that a worker reads only when told
to, so the standard must be a test: the bundled completeness test fails on
each built-in miss.

The check started with a baseline file of known misses that could only shrink.
The list became empty, and an empty list that each reader must check is dead
weight, so the file and its code are deleted. A change to a ranking rule can
make an item that is not part of the change miss. The fix is a better cue or a
better rule, not a line in a list.

A skill is also judged from the side of the orchestrator: for 1 of its trigger
phrases, search must return as `eligible` an offered teammate that is not
generic and has a link to the skill. A weak link (`available_skills`) counts,
because it is a true statement that the teammate can use the skill. The first
version counted only strong links, and 121 bundled skills missed only because
each link to them was a may-use link. To make each such link strong would
change what each worker loads at launch, a side effect that nobody asked for.
A generic teammate does not count, because the orchestrator reaches it as a
fallback and not by the skill's work, and a `blocks` link states that the
teammate must not use the skill.

## Consequences

- **A skill that only teammates with `offered: false` link is exempt from the
  orchestrator side.** horch starts those teammates itself, so the true answer
  to "which teammate do I start for this skill" is "none". The rule comes from
  the graph and reads no list of names. A skill with no link at all still
  misses.
- **The check treats `offer_when` as matched,** so a domain teammate is judged
  in a project of its kind. A teammate with `offered: false` is exempt, and a
  generic teammate is exempt from the rank rule.
- **A skill or a `brief_description` must rank in the first few hits.** The
  orchestrator and a worker read only those. A gating link needs `eligible` at
  any rank: the rank among eligible teammates is a choice for the
  orchestrator.
- **A miss on a built-in item fails (`horch skills graph check`, exit 1). A
  miss on a user teammate or an operator skill is a warning** and a
  `not_findable` row in `horch skills graph gaps`, so the operator's own
  machine keeps working.
- **The gate covers a fleet worker that adds a skill or a teammate, with no
  project skill.** `/validate-teammate` and `/validate-skill` are project
  skills in `.claude/skills/` of this repository, not bundled skills: a
  bundled skill ships to every machine and every project, where these checks
  mean nothing. They hold no rule of their own. Every pass or fail comes from
  a horch command or a test, so the skill and the tool cannot disagree.
