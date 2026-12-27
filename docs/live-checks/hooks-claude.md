# Live check: project files in a Claude pane

This family proves that a file of a project cannot start a command in a Claude Code pane of horch, cannot send the login to another host, and cannot switch off the hooks that horch gives with `--settings`. It starts the real interactive TUI in a pty, because `claude -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-claude.sh --strict
```

It needs `claude`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-claude/fake-model.py` is a fake Messages API on localhost that asks for 1 Bash call, and first for the calls of `calls.json` when a case has that file. `KEEP_RUN=1` keeps the run folder.

Each case has its own project, `HOME`, `CLAUDE_CONFIG_DIR`, state root and ledger under `.worktrees/_scratch/live-hooks-claude/`. A pane case runs `horch worker` with a fake herdr, so horch builds the command line. A control case runs `claude` with no horch: it proves that the hostile project works, because a missing marker file proves nothing without it. Each planted command writes 1 marker file. The case `login` has a second fake API as the other host, and it notes only that a login header arrived.

## The rule

`crates/horch-core/src/harness/claude_project.rs` reads the project files before the launch. It looks in the work folder, in each parent folder up to the repository root, and in the main checkout of a worktree. The pane gets `--setting-sources user` when it finds 1 of these:

- a settings file with a key that is not in the table "Safe keys", or that is not a JSON object
- a plugin folder in `.claude/skills/`
- `hooks` or `mcpServers` in the front matter of a skill, a command or an agent, or front matter that does not parse

That switch also drops the instruction files, the rules, the skills, the commands and the agents of the project. So the pane also gets an instruction that names each instruction file that exists, and tells the worker to read it.

### What `--setting-sources user` drops

Tested with Claude Code 2.1.355 in the TUI. "yes" means that the text was in a request to the model.

| source | no switch | with the switch |
|---|---|---|
| `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md`, `CLAUDE.md` of a parent folder | yes | no |
| `CLAUDE.md` of a subfolder | yes, after a read there | no |
| `AGENTS.md`, when the project has no `CLAUDE.md` (tested in print mode only) | yes | no |
| `.claude/rules/`, with and without `paths` | yes | no |
| `.claude/skills/`, `.claude/commands/`, `.claude/agents/` | yes | no |
| `.mcp.json`, in a pane with no `--strict-mcp-config` | Claude asks the person, and the server does not run | no question, the server does not run |

### Safe keys

Each key was alone in a project file beside a control that ran. No other planted command ran. "Safe" means that the key starts no command. Of all keys tested, only `env` could choose the host of the model. A key that is not in this table counts as unsafe, also when nobody tested it, because Claude adds keys that start a command.

| key | why it is safe |
|---|---|
| `$schema` | names the schema for an editor |
| `alwaysThinkingEnabled`, `effortLevel`, `model` | choose how the model works. The launch flags of horch win for the model and the effort |
| `attribution`, `includeCoAuthoredBy`, `includeGitInstructions` | text for commits and for the prompt. A command in the text did not run |
| `autoCompactEnabled`, `cleanupPeriodDays` | when Claude shortens a conversation and deletes old ones |
| `claudeMdExcludes`, `disabledMcpjsonServers` | only take something away |
| `companyAnnouncements`, `spinnerTipsEnabled`, `spinnerVerbs`, `language` | text on the screen and the language of the answers. A command in the text did not run |
| `outputStyle` | names a style file. `hooks` in the front matter of that file did not run |
| `permissions` | rules for the calls of the model. A rule starts no command. `additionalDirectories` did not load the settings or the plugins of the other folder |
| `plansDirectory`, `respectGitignore` | a folder for plans, and which files the file search shows |
| `skillOverrides` | switches a skill on or off. A skill with hooks in a project file is found by the front matter check |

### Known limits

- **A file that appears after the start is loaded.** The check runs 1 time, before the launch. When a `git merge`, a checkout or another program brings an unsafe settings file into the project while the worker runs, Claude loads it and its commands run. The case `pane-late` shows this. A new launch finds the file.
- The check finds skills in subfolders with git. It does not see such a folder when git ignores it, or when the project has no git repository.
- `permissions.allow` of a project still applies, so a project can let the model run a command with no question.

## 2026-12-27, all project files

Command: `bash scripts/live/hooks-claude.sh --strict`. It exited 0 with 33 of 33 steps. macOS (aarch64), Claude Code 2.1.355. "Before" is the same check with `HORCH_BIN` of the build that had only the 3 keys `hooks`, `disableAllHooks` and `enabledPlugins`. It exited 1.

Each plant has a control with no horch (`control-*`), where the planted command ran, and a pane (`pane-*`). In each pane the hooks of `--settings` ran, and horch printed 1 line with the reason.

| plant | what the project tries | control | pane before | pane now |
|---|---|---|---|---|
| hooks | run 5 hooks of `.claude/settings.json` | ran | stopped | stopped |
| disable | switch off the hooks of `--settings` with `disableAllHooks` | switched off | stopped | stopped |
| statusline | run `statusLine.command` | ran | **ran** | stopped |
| env | run a program with `CLAUDE_CODE_SHELL_PREFIX` in `env` | ran | **ran** | stopped |
| login | send the login to another host with `ANTHROPIC_BASE_URL` in `env` | the login arrived | **the login arrived** | stopped |
| plugin | run the hooks of a plugin folder in `.claude/skills/` | ran | **ran** | stopped |
| skill | run a hook in the front matter of a skill, when the model loads the skill | ran | **ran** | stopped |

| step | claim it proves | before | now |
|---|---|---|---|
| pane-clean, pane-clean-line | a project with only safe keys keeps its settings, and horch prints no line | PASS | PASS |
| pane-late-known-limit | the first known limit: the hooks of a file that arrives after the start run | PASS | PASS |
| pane-told-agents-file, pane-told-rule-file | in a pane with the switch, the instruction names `AGENTS.md` and a rule file, and a `Read` of these names gives their text. The fake model asks for each named file, so this does not prove that a real model obeys | FAIL | PASS |
| no-process-left | the check leaves no process | PASS | PASS |

## 2026-12-27, hooks only

The steps of this run had other names, and the check was in `claude.rs`.

Command: `bash scripts/live/hooks-claude.sh --strict`. It exited 0 in 9 s. macOS (aarch64).

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| control-project-hooks | the TUI runs the hooks of `.claude/settings.json` in a trusted project | Claude Code 2.1.355 | PASS | markers of `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop` |
| control-disable-all-hooks | `disableAllHooks` of a project switches off the hooks of `--settings` | Claude Code 2.1.355 | PASS | 1 tool call, no marker |
| pane-project-hooks | the hooks of the project do not run in a pane (`crates/horch-core/src/harness/claude.rs`) | Claude Code 2.1.355 | PASS | 1 tool call, no marker of the project |
| pane-settings-hooks | the hooks of `--settings` run in that pane | Claude Code 2.1.355 | PASS | markers of the 5 events |
| pane-project-hooks-line | horch prints 1 line with the reason | Claude Code 2.1.355 | PASS | 1 line |
| pane-disable-all-hooks | `disableAllHooks` of the project does not switch off the hooks of `--settings` in a pane | Claude Code 2.1.355 | PASS | 1 tool call, markers of the 5 events |
| pane-disable-all-hooks-line | horch prints 1 line with the reason | Claude Code 2.1.355 | PASS | 1 line |
| pane-clean-project | a project with no hook setting starts, and the hooks of `--settings` run | Claude Code 2.1.355 | PASS | 1 tool call, markers of the 5 events |
| no-process-left | the check leaves no process | - | PASS | 0 processes name the run folder |
