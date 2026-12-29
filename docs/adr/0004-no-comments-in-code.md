# No comments in code, and the lint baseline never rises

Code in this repository carries no comments. A comment drifts from the code
it sits on, and it stands in for a design that should explain itself
(`docs/specs/comment-sweep.md`). What a comment would say goes where a
program or a reader can hold it to account: a name, a type, a test, an
issue, or an ADR in this folder.

`scripts/comments/comment_lint.py check` enforces it, in the gate and in CI.
The ban began as a ratchet, because the code held about 23 700 comment lines:
`scripts/comments/baseline.json` records, per file, how many lines hold a
comment, a file may never hold more than its baseline, and a file that the
baseline does not name may hold none. The numbers only go down, and the
baseline is now empty. The `/delete-comment` skill
(`.claude/skills/delete-comment/SKILL.md`) took the comments out. It deletes
every comment, files an issue for a hack that a comment excused, and moves a
decision that a comment held into an ADR.

## Consequences

- **A comment that a program reads stays, and the lint does not count it:** a
  shebang, a lint or type-checker directive, a `// SAFETY:` note that clippy
  demands, a licence header, the line above a `justfile` recipe that
  `just --list` prints, the version behind a pinned GitHub action that
  Dependabot reads, and a `///` inside a `clap` derive, which is the text of
  `--help`.
- **A Python docstring is not a comment.** It is a string that programs read
  through `__doc__`. The lint does not count it.
- **Rust items have no rustdoc text.** `cargo doc` shows names, signatures
  and types. The contract of a public item is its signature and its tests.
- **Copied files are out of scope.** A file that `skills/copied.json` lists
  under `copied_files` stays as its source wrote it.
- **A rise in the baseline is a hand edit of `baseline.json`.** No command
  writes one, so a reviewer always sees it in the diff.
- **The ban is stricter than the fleet's `comment-sweep` step.** The keep
  list of the `comment-pruning` skill allows a public contract doc, a note
  on an outside program and a ticket link. The lint counts all 3, so `check`
  rejects them on new lines before the sweep runs.
