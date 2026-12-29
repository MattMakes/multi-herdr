# code-standard is the fleet authority for code rules, and a book skill loses every conflict

The fleet's house rules for code are in 1 own-text skill,
`skills/code-standard/SKILL.md`. It states the order of authority: the
project's own `AGENTS.md` and linters first, then `code-standard`, then the
craft skills, then the books. Before, several craft skills and the worker
briefing each stated rules on comments, names and function shape, and some of
them disagreed. Now a craft skill or a book names `code-standard` and adds
only what is specific to its own subject. It never restates or contradicts a
rule of `code-standard`.

A book skill (`book-*`) turns the method of 1 published book into steps and
checks, written in our own text. Its advice is general, so it must never
override a rule that was written for this fleet or this project. A teammate
names a book skill only in `available_skills`, with an informational link, and
never in `skills` or `skills_when`, so a worker loads it only when a step
needs it. The opening of each book's `SKILL.md` states that `code-standard`
(or our own skills) and the rules of the project win when the book says
something else. An ADR of the project also wins.

## Consequences

- **A change to a code rule is a change to `code-standard` only.** A skill
  that contradicts it is a review finding.
- **A project rule wins over `code-standard`,** so the fleet can work in a
  repository with other conventions.
- **The code teammates, the reviewers and the platform builders link
  `code-standard`,** so it is in their bundle.
- **Tests enforce the book rules** (`fu_c03_*` and `fu_c04_*` in
  `crates/horch-core/tests/skills_catalog/books.rs`): the lazy load, the
  precedence sentence and no fleet memory words. No bundled skill file holds a
  shop, affiliate or referral link, and none is a `NOTICE`, `LICENSE` or
  `COPYING` file, as ADR 0122 requires.
- **The changelog and the README name no source repository of a book skill.**
- **A conflict between 2 books is a review finding, not a ranking rule.**
