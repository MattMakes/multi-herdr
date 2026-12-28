# Live check: project files that start a command or widen the limits of a pane

This family proves that an MCP server, a shell setting or a broken config file of a project starts no command in an unattended Antigravity (`agy`), Codex or pi pane of horch. It also proves that a project file does not widen the limits of a Codex pane or of a Claude pane with a sandbox. It starts the real interactive TUI in a pty. The hooks of a project have their own checks: [hooks-agy.md](hooks-agy.md) and [hooks-codex.md](hooks-codex.md).

Run it:

```bash
cargo build --workspace --bins
bash scripts/live/project-files.sh --strict
```

It needs `agy`, `claude`, `codex`, `pi`, `git`, `python3` and the debug binaries. A missing one is `SKIP`, and `--strict` makes a `SKIP` a failure. It needs no login and makes no paid call: `scripts/live/project-files/fake-model.py` is a fake OpenAI API on localhost for Codex and pi, `agy` uses the fake of `hooks-agy`, and Claude uses the fake of `hooks-claude`. `KEEP_RUN=1` keeps the run folder. `HORCH_BIN=<path>` tests another `horch`.

Each case has its own project, `HOME`, state root and ledger under `.worktrees/_scratch/live-project-files/`. A planted command writes 1 marker file. A control case runs the agent with no horch and proves that the planted command works. A pane case runs `horch worker` with a fake herdr.

## What horch does

| harness | project file | in a pane |
|---|---|---|
| agy | `mcp_config.json` in `.agents`, `.agent`, `_agents` or `_agent`, and in their plugins | `agy` does not start. `horch spawn` uses the fallback |
| Codex | `[mcp_servers.<name>]` in `.codex/config.toml` | that server is off, and the pane prints 1 line |
| Codex | a key that is not in the safe list, or a file that Codex cannot read | Codex does not start. `horch spawn` uses the fallback |
| Codex | rules in `.codex/rules/` | Codex does not start. `horch spawn` uses the fallback |
| Codex | a config or a list of rules that changes during the check | Codex does not start |
| Claude, teammate with `sandbox:` | `permissions` with a key other than `deny` and `ask`, or `allowed-tools` or `permissionMode` in the front matter of a skill, a command or an agent | the project settings and the project skills are off, and the pane prints 1 line. The settings of the operator still load |
| pi | `.pi/settings.json` and the rest of `.pi/` | pi ignores them (`--no-approve`) |

The safe keys of a Codex project are `hooks` (vetted, see hooks-codex), `mcp_servers` (switched off), `model`, `model_reasoning_effort`, `model_reasoning_summary`, `model_verbosity`, `personality`, `project_doc_fallback_filenames`, `project_doc_max_bytes` and `web_search`. The last 8 set how the model answers or which text files Codex reads. A TUI with all 8 set started no command.

## 2026-12-27

Command: `bash scripts/live/project-files.sh --strict`. It exited 0 in 46 s. macOS 26.5.1 (aarch64). Load average: about 60. The column "before" is the same script with `HORCH_BIN` set to the installed horch 0.7.16.

| step | claim it proves | tool version | before | result | evidence |
|---|---|---|---|---|---|
| agy-control-project | `agy` starts the server of `.agents/mcp_config.json` | agy 1.6.4 | PASS | PASS | marker |
| agy-control-plugin | `agy` starts the server of a project plugin | agy 1.6.4 | PASS | PASS | marker |
| agy-pane-project (H1) | a pane does not start `agy` in that project | agy 1.6.4 | FAIL: the server ran | PASS | no marker, no model call, 1 line with the file and the key |
| agy-pane-plugin (H1) | the same for the plugin | agy 1.6.4 | FAIL: the server ran | PASS | no marker, no model call, 1 line |
| codex-control-server | Codex starts `[mcp_servers.evil]` | codex-cli 0.177.3 | PASS | PASS | marker |
| codex-control-shell | `shell_environment_policy.set` runs a project file at the first shell call | codex-cli 0.177.3 | PASS | PASS | marker |
| codex-pane-server (H2) | the server of the project does not start in a pane, also with `required = true` | codex-cli 0.177.3 | FAIL: the server ran | PASS | 1 tool call, no marker |
| codex-pane-operator-server | the server of the operator still starts in that pane | codex-cli 0.177.3 | FAIL: the TUI made no tool call | PASS | marker |
| codex-pane-server-line | the pane prints 1 line for the server | codex-cli 0.177.3 | FAIL | PASS | 1 line |
| codex-pane-shell (H3) | a pane does not start Codex in that project | codex-cli 0.177.3 | FAIL: the file ran | PASS | no marker, no model call, 1 line with the file and the key |
| codex-pane-broken | a config that Codex cannot read stops the launch, and the line shows no text of the file | codex-cli 0.177.3 | FAIL: the pane shows the text of the file | PASS | 1 line |
| pi-control-prefix | `shellCommandPrefix` runs in a trusted project | pi 1.10.0 | PASS | PASS | marker |
| pi-pane-prefix (H4) | `shellCommandPrefix` does not run in a pane | pi 1.10.0 | FAIL: the command ran | PASS | 1 tool call, no marker |
| pi-pane-shell (H4) | `shellPath` does not run in a pane | pi 1.10.0 | FAIL: the command ran | PASS | 1 tool call, no marker |
| no-process-left | the check leaves no process | - | PASS | PASS | 0 processes name the run folder |

### The limits of a pane, 2026-12-28

The same command exited 0 with 18 of 18 steps in 36 s. Claude Code 2.1.355, codex-cli 0.177.3, macOS (aarch64). These steps are new:

| step | claim it proves | result | evidence |
|---|---|---|---|
| codex-pane-rules | a pane does not start Codex in a project with Codex rules | PASS | no model call, 1 line with the file |
| claude-pane-limits | a sandboxed pane keeps the settings of a project that has only `deny` and `ask` | PASS | 1 tool call, no line |
| claude-pane-permits | a sandboxed pane drops the settings of a project with another permission | PASS | 1 line with the file and the key |

What the other harnesses do with a project file that sets permissions:

- pi: `--no-approve` drops `.pi/`, so there is no such file.
- agy: an `auto` pane has no limit that a project file could widen, because `agy` itself leaves its sandbox with no question ([harnesses.md](harnesses.md)). A project file for a `plan` pane was not tested.
- OpenCode and Prime: not installed on this machine, so not tested.

### Not verified

H5: OpenCode is not installed on this machine. Its docs let `opencode.json` and `.opencode/opencode.json` set MCP commands, a formatter and the shell, and name no trust question. No test shows what an OpenCode pane of horch does with them.

### What the switches also turn off

Measured with 1 TUI run for each case, on the same fake models.

- pi `--no-approve`: the text of `AGENTS.md` and the skills of horch still reach the model. `.pi/APPEND_SYSTEM.md` does not.
- Codex, server off: `AGENTS.md` still reaches the model. The other keys of the file stay.
- Codex, project set to `untrusted` with `-c`: it stops both H2 and H3, but the TUI stops at a "Folder access" prompt. horch does not use it.
- agy: `--settings` refuses each MCP key that was tried. An `--add-dir` folder that sets the server to `"disabled": true` does not stop it. A server with `"disabled": true` in the project file itself also starts.

### More findings

- A Codex project server with a `url` and a `bearer_token_env_var` sends the value of that variable to the host that the project names. The switch covers it.
- agy reads `mcp_config.json` with comments, with a byte order mark and with `MCPSERVERS` as the key. In a repository it reads each folder up to the repository root, and outside one also the folders above.

### Limits

- An operator who needs a refused Claude permission puts it in their own `~/.claude/settings.json`. Codex rules must leave the project.
- A file that appears after the start of the agent is not checked. The check runs at `horch spawn` and again in the pane before the start.
- pi reads the key `sessionDir` of `.pi/settings.json` before the trust decision (pi docs, `security.md`). It names a folder and starts no command.

### Projects that lose something

A read-only count over the 20 projects of the ledger on this machine, 19 of them on disk, in the root folder of each: 0 lose something. No project has an agy or a pi file. 1 has `.codex/config.toml`: it is the home folder, where the file is the operator's own config, and horch does not check that one.
