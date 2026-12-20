# Book skills load lazily and lose every conflict

A book skill (`book-*`) turns the method of 1 published book into steps and
checks, written in our own text. Its advice is general, so it must never
override a rule that was written for this fleet or this project. A teammate
names a book skill only in `available_skills`, with an informational link,
and never in `skills` or `skills_when`. A worker loads it only when a step
needs it. The opening of each book's `SKILL.md`, before the first `##`
heading, states that `code-standard` (or our own skills) and the rules of the
project win when the book says something else. An ADR of the project also
wins.

## Consequences

- `crates/horch-core/tests/skills_catalog.rs` enforces the rules:
  `fu_c03_*` the lazy load, `fu_c04_*` the precedence sentence and no fleet
  memory words, `fu_c05_*` no shop, affiliate or referral link in any
  bundled skill file. `skills_bundled_no_licence_files` refuses a `NOTICE`,
  `LICENSE` or `COPYING` file, as ADR 0122 requires.
- The changelog and the README name no source repository of a book skill.
- A conflict between 2 books is a review finding, not a ranking rule.
