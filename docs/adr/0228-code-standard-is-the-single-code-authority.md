# code-standard is the single fleet authority for code rules

The fleet's house rules for code are in 1 own-text skill,
`skills/code-standard/SKILL.md`. It states the order of authority: the
project's own `AGENTS.md` and linters first, then `code-standard`, then the
craft skills, then the books. Before, several craft skills and the worker
briefing each stated rules on comments, names and function shape, and some
of them disagreed. Now a craft skill or a book names `code-standard` and
adds only what is specific to its own subject. It never restates or
contradicts a rule of `code-standard`.

## Consequences

- The code teammates, the reviewers and the platform builders link
  `code-standard`, so it is in their bundle.
- A change to a code rule is a change to `code-standard` only. A skill that
  contradicts it is a review finding.
- A project rule still wins over `code-standard`, so the fleet can work in a
  repository with other conventions.
