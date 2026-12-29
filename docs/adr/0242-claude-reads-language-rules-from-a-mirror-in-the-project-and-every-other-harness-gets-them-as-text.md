# Claude reads language rules from a mirror in the project, and every other harness gets them as text

A language rule is 1 sentence, the reason, a bad and a good example, a
language and the file globs it applies to. It is 1 Markdown file in the format
of a Claude Code rule file (`paths` in the frontmatter), with extra keys of
horch (`horch-rule`, the format version, and the id, the language and the
state of the rule). Claude ignores the extra keys, so the same file serves the
store and the mirror. There are 2 stores with the same layout: the user store
`~/.config/horch/rules/` and the project store `<project root>/.fleet/rules/`,
which a team may commit. A project rule replaces a user rule with the same
`id`. A rule has 1 file, because it has its own id, evidence and state: it can
be added, archived, approved or declined alone, and a diff of a committed
store shows 1 rule at a time.

There were 4 ways to deliver a rule. (A) horch selects the rules and prints
the text in the brief and the claim for every harness: no native mechanism,
and every rule costs context at the start. (B) horch copies the active rules
to `.claude/rules/horch/` in the project, and Claude Code loads each rule when
the worker opens a matching file; other harnesses get text. (C) The copies go
to `~/.claude/rules/horch/`: every Claude session on the machine reads them,
and project rules leak into other projects. (D) `--add-dir` with
`CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`: it skips rules that set
`paths`, changes the launch argv and env, and turns on `CLAUDE.md` loading for
every other additional folder.

horch uses B. The mirror holds the active rules that match a tracked file of
the project. A rule costs context only after a matching file is opened, and
the launch argv, env and settings file do not change. The field
`Capabilities.rules_channel` is `NativeFiles` for Claude and `Prompt` for
every other harness, so code outside `harness/` reads the capability and never
a harness kind. Claude uses the native channel only when the setting
`claude_mirror` is true and the teammate's `setting_sources` is absent or
holds `project`. In every other case it gets the text of the prompt channel.

The mirror is made of copies, because a symlink does not load with `paths`.
One line, `.claude/rules/horch/`, goes into `<git common dir>/info/exclude`,
so no copy is committed by accident, and horch writes no mirror when
`info/exclude` cannot be written. horch refuses to write when the project
tracks `.claude/rules/horch/`, it never overwrites a tracked file, and it
keeps a file in that folder without the key `horch-rule`.

## Consequences

- **The file format and the 2 locations are hard to change after users have
  rule files.** A change of the format needs a new `horch-rule` version and a
  reader for the old one. A reader keeps each key it does not know, and
  refuses a higher version with "this horch is too old for rule format <n>".
- **horch writes into a user's project:** 1 folder and 1 line of
  `info/exclude`. `claude_mirror: false` turns it off, and `horch rules sync
  --remove` deletes the copies.
- **A project store that a team commits is a user-visible interface.** A
  script that archives a rule leaves a diff in `.fleet/rules/`.
- **The user store is `<home>/.config/horch`, like the roster overlay.** horch
  reads no `XDG_CONFIG_HOME` and no `APPDATA`, so the folder is the same on
  every host and in every test with a temp `HOME`.
- **Only the globs decide where a rule applies.** A rule applies to a task
  when 1 of its `paths` matches 1 path of the task. The `language` is a label,
  so no second detection of a language exists that could disagree with the
  globs. A rule with the language `all` is a general rule: it needs no
  `paths`, and every teammate gets it first.
- **Each pattern starts with `**/`.** The mirror sits at the project root, and
  a pattern anchored at the root does not match a file in a worktree below it.
- **`crates/horch-core/src/langrules/glob.rs` holds a small matcher,** because
  no glob crate is allowed (`scripts/check-deps.sh`). It has no `[...]`.
- **A mirror can be older than the store** until the next launch, the next
  worktree or `horch rules sync`. Every `horch rules` command that changes a
  store syncs the mirror of the current project.
- **A launch writes the mirror in the checkout where the worker starts,**
  because Claude Code in a worktree loads no rules of the main checkout.
  `horch rules` commands write only the main checkout, so `sync --remove` leaves
  the copies of a worktree until the worktree goes.
- **A native file channel for Codex and for agy is later work.** Neither is
  verified live. The capability makes each of them a change in 1 place.
- **A delivery error is a `NOTE` line** and never fails a launch or a claim.
- **This repository keeps `AGENTS.md` as its only instruction file** and has
  no rule store of its own.
