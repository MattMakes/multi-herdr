# Live check: project files in a Claude pane

This family proves that a file of a project cannot start a command in a Claude Code pane of horch, cannot send the login to another host, and cannot switch off the hooks that horch gives with `--settings`. It also proves that the hooks of horch (`horch hook run`) can deny a tool and refuse an end of turn there. It starts the real interactive TUI in a pty, because `claude -p` is not proof for a pane.

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/hooks-claude.sh --strict
```

It needs `claude`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/hooks-claude/fake-model.py` is a fake Messages API on localhost that asks for 1 Bash call, and first for the calls of `calls.json` when a case has that file. `KEEP_RUN=1` keeps the run folder.

A case ends when Claude Code writes the `turn_duration` entry of the turn in its transcript, which comes after the `Stop` hooks, plus 3 s. A case with no such entry ends after 60 s.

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

- **A file that appears after the start can be loaded.** horch reads the project files 1 time, before the launch. When a `git merge`, a checkout or another program brings an unsafe settings file into the project while the worker runs, Claude Code can load it and run its commands. The effect is not certain: Claude Code learns of the file from the file events of the system, and on a busy Mac it did not notice such a file for 30 s. A new launch finds the file. The case `pane-late` tests that: it launches 1 project 2 times and adds the file between the launches. No step tests whether Claude Code loads the file while a worker runs.
- The check finds skills in subfolders with git, also in a submodule and in another repository inside the project. It does not see such a folder when git ignores it, or when the project has no git repository.
- `permissions.allow` of a project still applies, so a project can let the model run a command with no question.

## 2026-12-28, the same result each time

Command: `bash scripts/live/hooks-claude.sh --strict`, 5 times, each followed by `hooks-codex.sh`. All 5 runs exited 0 with 45 of 45 steps. macOS (aarch64), Claude Code 2.1.355. Load average: 55 to 265.

2 parts of the check waited for a time:

| fault before | cause | now |
|---|---|---|
| `pane-late-known-limit` failed in run 5 of 10 | the step needed Claude Code to notice a new settings file within 8 calls. It did not in 30 s | `pane-late` launches 2 times |
| with a `Stop` hook of 5 s, `pane-gate-2-stops` had `turn-gate:block` and no `turn-gate:pass` | the pty driver stopped Claude Code 3 s after the last reply of the fake model, while the `Stop` hooks ran | the driver waits for the end of the turn |

These steps replace `pane-late-known-limit`:

| step | claim it proves | result | evidence |
|---|---|---|---|
| pane-late-first-launch | a launch with only safe keys prints no line | PASS | 1 tool call, 0 lines |
| pane-late-next-launch-line, pane-late-next-launch | the next launch finds the file that arrived | PASS | 1 line, no marker of the project |
| pane-late-next-launch-settings-hooks | the hooks of `--settings` run in that launch | PASS | markers of the 5 events |

With a build that runs no hook of horch and reads no project file, the check exited 1 with 25 failed steps.

## 2026-12-27, a repository inside the project

macOS (aarch64), Claude Code 2.1.355. 1 run of 3 more cases with the helpers and the fake model of this check. The cases are not in `scripts/live/hooks-claude.sh`. "Before" is the same run with the `horch` of commit `be197c9f3`.

| step | claim it proves | before | now |
|---|---|---|---|
| control-nested | with no horch, Claude loads a skill of another repository inside the project after a read there, and its hook runs | PASS | PASS |
| pane-nested, pane-nested-line | the hook does not run in a pane, and horch prints 1 line with the reason | FAIL | PASS |
| pane-prompt | Claude uses `--append-system-prompt-file` and `--append-system-prompt` together: 1 request has the system prompt of the teammate and the list of instruction files | PASS | PASS |
| no-process-left | the check leaves no process | PASS | PASS |

## 2026-12-27, the hooks of horch

Command: `bash scripts/live/hooks-claude.sh --strict`. It exited 0 with 42 of 42 steps, 2 times in a row, in 73 s and 101 s on a loaded machine. macOS (aarch64), Claude Code 2.1.355. The 33 steps of the table below also passed. These steps are new:

| step | claim it proves | result | evidence |
|---|---|---|---|
| pane-deny-tool, pane-deny-runner | a `pre_tool` hook of the type `run` that exits 2 with `on_fail: block` stops the tool, and its reason is on the screen | PASS | the file of the command does not exist, the screen has `live-hook-says-no`, telemetry has `live-deny:block` |
| pane-gate-2-stops, pane-gate-1-more-turn | the first stop with a `working` task is refused, and the second stop passes. The fake model runs `horch ledger claim` in the pane first | PASS | telemetry has `turn-gate:block turn-gate:pass`, and the model got 2 requests after its last tool result |
| pane-gate-reason | the reason is on the screen | PASS | `hook turn-gate: Task T-1 is still open.` |
| pane-gate-notice | the second stop queues 1 notice for the orchestrator | PASS | 1 file in `mail/w1/pending` |
| pane-gate-no-mark | a runner that works leaves no `runner-failed` | PASS | 0 marks |
| pane-killed-mark, pane-killed-turn-ends | a runner that dies from SIGKILL lets the turn end and leaves `runner-failed` beside `spec.json` | PASS | 1 mark, and the model got 1 request after its last tool result |

This run found 2 things:

- `turn-gate` named the task by its ledger id and not as `T-1`. The fix is in the same change.
- In auto mode, Claude ignores the allow rule `Bash` for a command that it wants to check on the server, and it asks the person. A fake API has no such check. The case has the narrow rule `Bash(<horch> ledger claim)` for this reason.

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
