# Language rules are Claude rule files in the horch config folder and in `.fleet/rules`

A language rule is 1 sentence, the reason, a bad and a good example, a
language and the file globs it applies to. It is 1 Markdown file in the format
of a Claude Code rule file (`paths` in the frontmatter), with the extra keys
`horch-rule` (the format version, `1`), `id`, `language`, `state`, `kind` and
`detects`. Claude ignores the extra keys, so the same file serves the store and
the mirror. A reader keeps each key it does not know. A reader refuses a
higher `horch-rule` with "this horch is too old for rule format <n>". There
are 2 stores with the same layout: the user store `~/.config/horch/rules/` and
the project store `<project root>/.fleet/rules/`, which a team may commit. A
project rule replaces a user rule with the same `id`. A rule with the language
`all` is a general rule: it needs no `paths`, and every teammate gets it
first.

- **Config folder:** the user store follows the rule of the roster overlay
  (`<home>/.config/horch`, `crates/horch-core/src/runtime/paths.rs`
  `config_root`). horch reads no `XDG_CONFIG_HOME` and no `APPDATA`, so the
  folder is the same on every host and in every test with a temp `HOME`.
- **1 file per rule:** a rule has its own id, its own evidence file and its
  own state. A rule can be added, archived, approved or declined alone, and a
  diff of a committed store shows 1 rule at a time.
- **Glob only:** a rule applies to a task when 1 of its `paths` matches 1 path
  of the task. The `language` is a label. No second detection of a language
  exists that could disagree with the globs.
- **Glob prefix:** each pattern starts with `**/`. The mirror sits at the
  project root, and a pattern anchored at the root does not match a file in a
  worktree below it.

## Consequences

- The file format and the 2 locations are hard to change after users have
  rule files (doors 1 and 2 of the design). A change of the format needs a new
  `horch-rule` version and a reader for the old one.
- No glob crate is allowed (`scripts/check-deps.sh`), so
  `crates/horch-core/src/langrules/glob.rs` holds a small matcher. It supports
  `**/`, `*`, `?` and `{a,b}`, and no `[...]`.
- A project store that a team commits is a user-visible interface: a script
  that archives a rule leaves a diff in `.fleet/rules/`.
- This repository keeps `AGENTS.md` as its only instruction file and has no
  rule store of its own.
