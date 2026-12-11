# Validation skills for this repository are project skills, not bundled skills

`/validate-teammate <name>` and `/validate-skill <id>` are Claude Code project
skills in this repository's `.claude/skills/`, beside `/push-pr`, `/release`,
`/delete-comment` and `/tune-fleet`. Each runs after a teammate or a skill
exists, and runs every check and the searches as 1 step.

They are not bundled skills. They are not in the skill catalog and not
compiled into horch. They have no logic graph, no `skill_links` entry and no
row in `skills/copied.json`. No fleet worker loads them, and search does not
return them.

They are tools for work on this repository. A bundled skill ships to every
machine and every project, where these checks mean nothing. A fleet worker
needs no project skill: the findability check in the bundled completeness
test is the gate ([ADR 0214](0214-a-built-in-skill-or-teammate-must-be-findable-and-the-baseline-of-misses-only-shrinks.md)).

## Consequences

- **The skills hold no rule of their own.** Every pass or fail comes from a
  horch command or a test, so the skill and the tool cannot disagree.
- **They have no automated test,** like the other project skills.
- **The recipes name them** in their verification sections.
