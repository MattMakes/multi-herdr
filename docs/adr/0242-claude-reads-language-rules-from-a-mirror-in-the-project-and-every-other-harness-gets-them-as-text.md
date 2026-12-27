# Claude reads language rules from a mirror in the project, and every other harness gets them as text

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
`Capabilities.rules_channel` (`crates/horch-core/src/harness/capabilities.rs`)
is `NativeFiles` for Claude and `Prompt` for every other harness, so code
outside `harness/` reads the capability and never a harness kind. Claude uses
the native channel only when the setting `claude_mirror` is true and the
teammate's `setting_sources` is absent or holds `project`. In every other case
it gets the text of the prompt channel. The mirror is made of copies, because
a symlink does not load with `paths`. One line, `.claude/rules/horch/`, goes
into `<git common dir>/info/exclude`, so no copy is committed by accident, and
`horch` writes no mirror when `info/exclude` cannot be written. horch refuses
to write when the project tracks `.claude/rules/horch/`, and it never
overwrites a tracked file. A file in that folder without the key `horch-rule`
is kept.

## Consequences

- horch writes into a user's project: 1 folder and 1 line of
  `info/exclude` (door 4 of the design). `claude_mirror: false` turns it off,
  and `horch rules sync --remove` deletes the copies.
- A mirror can be older than the store until the next launch, the next
  worktree or `horch rules sync`. Every `horch rules` command that changes a
  store syncs the mirror of the current project.
- A launch writes the mirror in the checkout where the worker starts, because
  Claude Code in a worktree below the main checkout loads no rules of the main
  checkout. `horch rules` commands write the main checkout, so
  `sync --remove` there leaves the copies of a worktree until the worktree goes.
  A worker that starts in the main checkout and reads a file in a worktree with
  its own copies gets each rule 2 times.
- A native file channel for Codex (`$CODEX_HOME/AGENTS.md`) and for agy
  (`.agents/rules/`) is later work. Neither is verified live. The capability
  makes each of them a change in 1 place.
- A delivery error is a `NOTE` line and never fails a launch or a claim.
