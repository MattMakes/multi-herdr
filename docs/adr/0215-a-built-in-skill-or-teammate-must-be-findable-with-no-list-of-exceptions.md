# A built-in skill or teammate must be findable, with no list of exceptions

A skill or a teammate is findable when search returns it for its own cues.
The check is `crates/horch-core/src/skill_graph/search/findability.rs`. It
calls the same search as the commands, so the check and the commands cannot
disagree.

- **A skill, worker side:** a search with each depth-0 trigger phrase alone
  returns the skill in the top 3 skills.
- **A skill, orchestrator side:** for at least 1 of those phrases, the
  eligibility search returns as `eligible` a teammate that is offered, is not
  generic, and has a strong or weak link to the skill. A `blocks` link does
  not count. A skill is exempt from this side when it has 1 or more links
  and each teammate that links it has `offered: false`. A skill with no such
  link misses as "no link from an offered teammate".
- **A teammate:** a search with its `brief_description` returns it as
  `eligible` in the top 3 teammates, and for each gating link, a search with
  the first depth-0 trigger of the linked skill returns it as `eligible` at
  any rank.

The check treats `offer_when` as matched, so a domain teammate is judged in a
project of its kind. A teammate with `offered: false` is exempt, and a generic
teammate is exempt from the rank rule.

`horch skills graph check --skill`, `--teammate` and `--require-all` run the
check and print each query, its rank and pass or fail. A miss on a built-in
item is a problem (exit 1). A miss on a user teammate or an operator skill is
a warning and a `not_findable` row in `horch skills graph gaps`.

Before this check, a skill could pass every check and never appear in a
worker's results. The recipes are documents that a worker reads only when
told to, so the standard must be a test.

## Why a weak link counts on the orchestrator side

The orchestrator side measures what the orchestrator sees: a search that
returns an eligible teammate who can do the skill's work. A may-use link
(`available_skills`) from a domain teammate is a true statement that the
teammate can use the skill. The first version counted only strong links, and
121 bundled skills missed only because each link to them was a may-use link.
To make each such link strong would change what each worker loads at launch,
a side effect that nobody asked for. Eligibility still comes from search, so
a weak link passes only when search returns its teammate as `eligible` for
the skill's own trigger. A generic teammate does not count, because the
orchestrator reaches it as a fallback, not by the skill's work. A `blocks`
link states that the teammate must not use the skill.

## Why a skill that only teammates not offered link is exempt

The orchestrator side asks "which teammate do I start for this skill". For a
skill that only `orchestrator`, `orchestrator-codex` or `comment-remover`
links, the true answer is "none": horch starts those teammates itself, and
the orchestrator or a finish step uses the skill. A miss there measured the
wrong thing. The rule comes from the graph, so it also covers the names of
`ORCHESTRATOR_ONLY_SKILLS`, and the check does not read that list. A skill
with 1 offered linker is not exempt: search must return that teammate.

## No list of exceptions

The bundled completeness test fails on each built-in miss. The check started
with a baseline file of known misses that could only shrink. The list became
empty, and an empty list that each reader must check is dead weight, so the
file and its code are deleted. A change to a ranking rule can make an item that
is not part of the change miss. The fix is a better cue or a better rule, not a
line in a list.

## Parameters

- **`SKILL_TRIGGER_RANK` and `BRIEF_DESCRIPTION_RANK` = top 3.** The
  orchestrator and a worker read the first few hits. A skill at rank 8 is
  not found in practice.
- **`GATING_LINK_RANK` = any rank.** A gating link proves that the teammate
  is eligible for the skill's work. Its rank among other eligible teammates
  is a choice for the orchestrator.

## Consequences

- **The gate covers a fleet worker that adds a skill or a teammate,** with no
  project skill: the workspace tests and the gate run the bundled
  completeness test.
- **The operator's own machine keeps working.** User items miss as warnings.
- **`horch teammates --new` prints the check command** for the new name.
