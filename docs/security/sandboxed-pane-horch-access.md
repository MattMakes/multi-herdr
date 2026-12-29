# Sandboxed pane horch access: what a steered pane can do

Review of ticket T-19 (run `skill-intake`). Date: 2026-11-05. Code at
commit `6e5c021b` (T-2, "Sandbox: open horch's state root, ledger folder and
sockets to sandboxed Claude panes").

## Scope and threat model

Threat: a skill-intake role worker (auditor or analyst) reads hostile skill
text. A prompt injection steers it. The steered role runs any command its
Bash allows, inside Claude Code's OS sandbox (Seatbelt on macOS, bwrap on
Linux).

T-2 (`overlay_horch_paths`, `crates/horch-core/src/harness/claude.rs:819`)
adds these entries to every Claude teammate that has a `sandbox:` block:

| sandbox key | entry | source |
|---|---|---|
| `filesystem.allowRead`, `filesystem.allowWrite` | state root (`~/.local/state/horch`) | `LaunchEnv::state_root` = `Paths::state_root` |
| `filesystem.allowRead`, `filesystem.allowWrite` | ledger folder (`~/.horch`) | `LaunchEnv::ledger_dir` = parent of `Paths::ledger_db` |
| `network.allowUnixSockets` | state root (subpath: covers `channels/<ws>.sock`) | `LaunchEnv::state_root` |
| `network.allowUnixSockets` | `$HERDR_SOCKET_PATH` (`~/.config/herdr/herdr.sock`) | `LaunchEnv::herdr_socket` |

The grant is the same for every sandboxed teammate. It is not limited to
skill-intake roles, to one workspace, to one run or to one project.

These are the grants of the review date. R1 to R10 describe them. No pane has
them now: C1 to C3 closed them for a `report` pane, and T-992 for a `full` pane
(see "The task ledger is closed to a sandboxed Claude pane").

Method: static analysis of `crates/` and `herdr-docs/`, plus the T-2
re-probe evidence in `docs/live-checks/skill-intake.md`. No exploit ran
against a live pane. No new pane was started for this review.

Severity scale (for a steered contaminated role):

- Critical: the role leaves the OS sandbox, or makes unsandboxed code or an
  unsandboxed agent act for it, with no human step.
- High: the role changes what another agent reads or does, or breaks the
  clean-room wall, with no human step.
- Medium: the role reads data outside its side root, or blocks fleet work.
- Low: a narrow race or a nuisance.

## Process fact used by several risks

A pane process is a child of the herdr server, not of the process that asked
for the pane. The parent chain of this review's own shell is:
`zsh <- claude <- horch (worker) <- herdr (server) <- herdr (client) <- zsh <- login`.
So a pane that a sandboxed process asks herdr to create runs outside the
caller's Seatbelt profile. The `horch` worker process that is the parent of
`claude` is also outside the sandbox: Claude Code sandboxes only its Bash
tool and that tool's children.

---

## R1: Run any command outside the sandbox through the herdr socket

**Capability.** The herdr socket has no authentication and exposes the full
herdr API. A sandboxed pane that can connect to it can:

- create a pane and run a command in it (`pane.split`, then `herdr pane run
  <pane> <command>`; or `layout.apply` with an argv `command`). That process
  is a child of the herdr server, so it has no sandbox: full network, full
  home directory, `~/.ssh`, `~/.config/gh`.
- run `horch spawn <teammate> --exact "<task>"` for a teammate with no
  sandbox (for example `opus`), or with `HORCH_TEAMMATES_DIR=<a folder it
  wrote>` for a teammate file it wrote itself (any `permission_mode`, no
  `sandbox:`).
- persist: `plugin.link` registers a plugin whose startup hooks run at every
  herdr start (`plugins.json` next to `session.json`).

**Evidence.**

- `herdr-docs/socket-api.md:99` lists `pane.split`, `pane.send_text`,
  `pane.read`, `pane.close` and the plugin methods; `:211` says
  process-launching methods accept `env`; `:352-354` plugin startup hooks
  and the persistent registry; `:461-466` the transport is newline JSON on a
  Unix socket with no auth step.
- `herdr-docs/cli-reference.md:170` (`pane split ... --env`), `:196`
  (`pane run <pane_id> <command>`).
- `crates/horch-core/src/harness/claude.rs:834` (`let sockets =
  [&env.state_root, &env.herdr_socket];`) adds the socket.
- `docs/live-checks/skill-intake.md`, "Re-probe after ticket 02", round 2:
  `horch spawn smoke` from sandboxed pane `probe-importer-4` exited 0 and
  started pane `w29:pG`. That is the same herdr call path.
- `crates/horch-core/src/runtime/context.rs:374`: `HORCH_TEAMMATES_DIR` from
  the environment selects the roster.
- Spec section 6.1 H-1: `horch spawn` has no caller check.

**Severity.** Critical. Status: CONFIRMED (spawn from a sandboxed pane works;
the spawned process is outside the caller's sandbox by the process chain
above).

**Status: C1 done in commit `f5bfc2eb` (ticket T-20).** See "C1 to C3 as
built" below.

**Proposed change (C1).** Do not give a role pane the herdr socket or the
state-root socket subpath. Add a teammate key `horch_access: report`
(default stays `full`). For `report`, `overlay_horch_paths` grants only 1
socket: `<state_root>/report/<record_id>.sock`. The pane's own `horch`
worker process (the unsandboxed parent of `claude`) creates and serves that
socket. It accepts 3 verbs and nothing else:

- `progress <text>`: the parent records `horch ledger progress` for its own
  worker row;
- `tell <text>`: the parent sends the text to the brief's report target (the
  controller role) only, tagged with the brief's role;
- `done <text>`: the parent runs the `horch done` path for its own record.

The `horch` CLI uses that socket when `HORCH_REPORT_SOCKET` is set and
refuses every other subcommand in that mode. Identity comes from the socket
(1 per pane, made by the parent), never from the environment.

Why not the ticket's "herdr socket proxy that only allows the commands horch
tell needs": `horch tell` needs `pane.send_text` to an arbitrary pane id and
`horch done` needs `pane.close`. A proxy must then know which pane is the
allowed target and which is the caller, which is the brief. That is the
report socket with a larger surface (raw herdr JSON).

The controller (`skill-importer`) keeps `full`: it runs `horch spawn`. It
reads only `intake` output, never source text (spec 6.3). See C6.

**Files the change touches.** `crates/horch-core/src/harness/claude.rs`
(`overlay_horch_paths`), `crates/horch-core/src/harness/launch.rs`
(`LaunchEnv`: record id, report socket path), `crates/horch-core/src/roster/`
(the `horch_access` key on `Teammate`, parse and validation),
`crates/horch-core/src/execution/lifecycle.rs` (serve the socket for the
life of the agent), a new `crates/horch-core/src/messaging/report.rs`
(protocol), `crates/horch/src/cmd/messaging.rs` (`tell`, `done` client mode),
`crates/horch/src/cmd/taskledger.rs` (`progress` client mode),
`crates/horch-core/src/runtime/context.rs` (`HORCH_REPORT_SOCKET`),
`teammates/_template.md` (document the key), the 5 `teammates/intake-*.md`
files when they exist.

---

## R2: Type text into any pane, as the operator or as any role

**Capability.** Through the herdr socket the pane can type into every pane
of every workspace: the orchestrator, the skill-intake controller, a
clean-side writer or reviewer, a worker of another project, and an
operator's plain shell (where Enter runs a command outside any sandbox).

The `horch` binary makes the forgery easy:

- `env -u HORCH_ROLE horch tell orchestrator "<text>"` sends an untagged
  line. The code comment says an untagged line "reads as the human
  operator".
- `HORCH_ROLE=<any role> horch tell ...` sends a line tagged as that role.

**Evidence.**

- `herdr-docs/socket-api.md:99` (`pane.send_text`, `pane.send_keys`,
  `pane.send_input`), `herdr-docs/cli-reference.md:196-201` (`pane run`
  submits text plus Enter).
- `crates/horch/src/cmd/messaging.rs:43-50` (doc comment: untagged line
  reads as the operator), `:62` (sender is `ctx.worker.role`, from
  `HORCH_ROLE`), `:184` (`None => text.to_string()`: no tag).
- Spec 6.1 H-5: `horch tell <ROLE>` reaches any registered role and wakes an
  idle session.

**Severity.** High. Status: CONFIRMED by code. The orchestrator and the
operator's shells have no sandbox, so a typed instruction can become
unsandboxed action. It needs the target agent to obey the text; R1 does not.

**Proposed change.** C1 removes the socket. With C1 the only text path out
of a role pane is `tell` to the brief's report target, tagged by the parent.

**Files the change touches.** As C1.

---

## R3: Read the screen of any pane

**Capability.** `herdr pane read <pane> --source recent --lines N` and
`agent.read` return the visible text and scrollback of any pane: other
workers' live sessions, the orchestrator, other projects, operator shells.
This is a live view of other sessions' transcripts.

**Evidence.** `herdr-docs/socket-api.md:99` (`pane.read`, `agent.read`),
`:625-633` ("Reading panes"). `pane.list` and `session.snapshot`
(`:111`) give every pane id.

**Severity.** Medium alone (the role has no network, so it needs R1, R2 or
R6 to move the data out). For skill-intake it also lets a clean-side role
read a contaminated pane, but a clean role is not the steered party in this
threat model.

**Proposed change.** C1.

**Files the change touches.** As C1.

---

## R4: Edit the task ledger directly

**Capability.** `~/.horch` is writable, so the pane can open
`~/.horch/ledger.sqlite3` with `sqlite3` (on the PATH on macOS, and not on
the role deny list in spec 6.4) and change any row of any run of any
project:

- set `tasks.land_check` of another task. `horch ledger finish` of that
  task's worker runs it as `$SHELL -c <land_check>`. For a Claude worker
  that process is not sandboxed. This is code execution outside the sandbox.
- set `tasks.task_file` to a ticket the pane wrote. The next claimer is told
  to "read the ticket file ... and follow it exactly".
- set task, step and worktree status: mark finish steps passed or a task
  done, or make the watchdog reap or ignore a worker.
- write the `evidence/` folder that finish steps read.

**Evidence.**

- `crates/horch-core/src/taskledger/schema.rs:80` (`task_file TEXT`), `:92`
  (`land_check TEXT`), `:295-312` (`task_steps` with `status`,
  `evidence_path`, `verdict`).
- `crates/horch-core/src/taskledger/finish/land.rs:226-231`
  (`check_command` reads `cx.task.land_check`), `:236-252`
  (`check_process`: `Command::new(&cx.tools.shell)` then `-c <command>`; the
  Codex sandbox wraps it only when `sandboxed` is true, which is the Codex
  case).
- `crates/horch/src/cmd/taskledger.rs:2156` and
  `crates/horch/src/cmd/worktree.rs:218`: the evidence root is the ledger
  folder's `evidence/`.
- `crates/horch-core/src/harness/claude.rs:833` adds `env.ledger_dir` to
  `allowWrite`.

**Severity.** Critical. Status: CONFIRMED by code (`land_check` path).
Not reproduced against the live ledger.

**Status: C2 done in commit `f5bfc2eb` (ticket T-20).**

**Proposed change (C2).** For `horch_access: report`, do not add the ledger
folder to `allowRead` or `allowWrite`. `progress` and `done` go through the
report socket (C1); the unsandboxed parent writes the ledger.

Why not the ticket's "ledger writes only through the horch binary": inside
the sandbox the `horch` binary and `sqlite3` have the same file rights, so
the sandbox cannot let one write and stop the other. And the binary trusts
the environment for identity (R5).

**Files the change touches.** `crates/horch-core/src/harness/claude.rs`
(`overlay_horch_paths`). The rest is in C1.

---

## R5: horch commands trust the environment for identity

**Capability.** Even without raw file or socket access, the `horch` binary
lets the pane act as another worker, or as the orchestrator, by setting
environment variables:

- `HORCH_ROLE` sets the sender tag of `horch tell` (R2).
- `HORCH_WORKER_ID` and `HORCH_RECORD_ID` select the ledger row and session
  record that `horch ledger progress`, `horch ledger done` and `horch done`
  change.
- `horch ledger waive` refuses a non-orchestrator caller, but the caller is
  `HORCH_WORKER_ID`. Set it to the orchestrator's worker id (readable from
  the ledger) and the check passes.
- `horch ledger cancel`, `requeue`, `unblock`, `add` and `stop` have no
  caller check. `stop` signals the PIDs that a row records.

**Evidence.**

- `crates/horch-core/src/runtime/context.rs:330-338` (`role`, `record_id`,
  `worker_id` from `HORCH_ROLE`, `HORCH_RECORD_ID`, `HORCH_WORKER_ID`).
- `crates/horch/src/cmd/taskledger.rs:948-958` (`waive_cmd`: caller from
  `worker_id_opt(ctx)`, then a kind check on that row).
- `horch ledger --help`: `cancel`, `requeue`, `unblock` are labelled
  "(orchestrator)" in text only; no other caller check appears in
  `crates/horch/src/cmd/taskledger.rs` (search for "only the orchestrator"
  finds 1 hit, in `waive_cmd`).

**Severity.** High. Status: CONFIRMED by code. With C1 and C2 the role pane
has no ledger or herdr access, so the `horch` binary cannot reach the ledger
from it, and R5 leaves the skill-intake threat model. It stays true for
every unsandboxed worker.

**Proposed change (C4).** Follow-up, not needed for skill-intake: resolve
the caller from herdr's `pane.current` for the caller's pane, and check the
ledger row's recorded pane, instead of `HORCH_WORKER_ID`; gate the
orchestrator commands the same way.

**Files the change touches.** `crates/horch/src/cmd/taskledger.rs`
(`worker_id_opt`, `waive_cmd`, `cancel`, `requeue`, `unblock`, `stop`
handlers), `crates/horch/src/cmd/messaging.rs` (`tell_outcome`).

---

## R6: Change what other workers load from the state root

**Capability.** The state root is writable. These files there are read
later by an unsandboxed process or agent:

- `skill-bundles/<execution_id>/skills/<id>/SKILL.md`: the fleet copy of each
  worker's skills. A worker loads a skill body when its step comes up, so a
  change reaches a live worker. This review's own brief says to use the
  fleet copy under `~/.local/state/horch/skill-bundles/...`. Files are mode
  0644 and owned by the same user: only the sandbox stood in the way.
- `herdr-orchestration-<ws>/<role>.brief.json`: `claude_bin`, `codex_bin`,
  `bin_overrides`, `teammates_dir`, `task` and `report_to`. `horch worker`
  applies the binary overrides at launch and `horch restore` reads the brief
  to relaunch a pane. A changed `claude_bin` runs an attacker binary,
  without a sandbox, the next time that role starts, resumes or is restored.
- `herdr-orchestration-<ws>/<role>.id`: the pane id of a role. A changed
  `orchestrator.id` sends every worker's tell push to another pane.
- `claude/system-prompts/<name>-<hash>.md`: the launch rewrites the file
  when its bytes differ, then `claude` reads it. Only a write in that window
  has an effect.

**Evidence.**

- `crates/horch-core/src/skills/materialize.rs:31` and
  `crates/horch-core/src/skills.rs:132` (bundle root under the state root).
- `crates/horch-core/src/messaging/mailbox.rs:62` (registry dir
  `herdr-orchestration-<ws>` under the state root), `:218-232` (`.id` and
  `.brief.json` files), `:371` (`read_brief`; `private::check` tests mode
  and owner only).
- `crates/horch-core/src/execution/lifecycle.rs:850-876` (`load_brief`, then
  `self.ctx.apply_overrides(&brief.overrides())`).
- `crates/horch-core/src/messaging/brief.rs:108-118` (`overrides`: `claude_bin`
  and `codex_bin` fill the binary overrides).
- `crates/horch/src/cmd/restore.rs:131` (restore reads the brief).
- `crates/horch-core/src/harness/claude.rs:144-155` (`install_system_prompt`).

**Severity.** Critical (skill bundles and brief binaries). The `.id` file is
High. The system prompt file is Low (a race). Status: CONFIRMED by code.

**Status: C3 done in commit `f5bfc2eb` (ticket T-20).**

T-27 (`769dd9cf`): a sandboxed pane reads its own bundle (`additionalDirectories`, `allowRead`) and cannot write it (`deny` Edit/Write, `denyWrite`); a `full` pane can still write other bundles through the state root.

T-28 (`d22e110d`): a sandboxed `full` pane gets `<state>/skill-bundles` in `denyWrite` and `Edit`/`Write` deny rules, so it writes no bundle with any tool; its `horch spawn` skips the state sweep and writes no stamp.

T-35 (`0b69bb56`): a sandboxed `full` pane reads the roster folders `horch spawn` loads (`$HORCH_TEAMMATES_DIR`, `~/.config/horch/teammates`) through `allowRead` and `additionalDirectories`, and cannot write them (`denyWrite`, `Edit` deny).

T-991 (run `ecc-adoption`): a sandboxed `full` pane gets each folder in `READ_ONLY_STATE_DIRS` in `denyWrite` and `Edit`/`Write` deny rules, and horch makes these folders before the pane starts. horch checks a brief that it reads again, and the pane of a role, against the session record ([ADR 0273](../adr/0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)). The session record is in the task ledger, which is closed to a Codex pane (T-858) and to a sandboxed Claude pane (T-992), so this check is complete for both.

**Proposed change (C3).** For `horch_access: report`, do not add the state
root to `allowRead` or `allowWrite`. With C1 the pane writes nothing there.

Why not the ticket's "per-pane mailbox path instead of the whole state
root": with C1 the parent enqueues the durable mail, so the pane needs no
mailbox path. A per-pane outbox dir would still need a reader that trusts
the dir as the sender, which is the same binding as the socket, with more
files to check.

Follow-up (C5): integrity for unsandboxed readers, which matters for Codex
panes (the state root is writable from a Codex pane, `paths.rs:91-94`,
#181): make bundle files read-only and check their catalog hash at load;
take binary overrides from the spawn command only, not from the brief file
on restore.

**Files the change touches.** C3: `crates/horch-core/src/harness/claude.rs`
(`overlay_horch_paths`). C5: `crates/horch-core/src/skills/materialize.rs`,
`crates/horch-core/src/execution/lifecycle.rs`,
`crates/horch/src/cmd/restore.rs`.

---

## R7: Forge, hide or delete mail and relay messages

**Capability.**

- Write a JSON file into `mail/<ws>/pending/` (orchestrator mail) or
  `mail/<ws>/roles/<role>/pending/` with any `from` and `text`. The courier
  and `horch inbox` deliver it as that sender.
- Move or delete pending mail: hide a role's `DONE` from the controller, or
  a `QUESTION:` from the orchestrator.
- Connect to `channels/<ws>.sock` and send `Message { from, text }`. The
  relay writes a `notifications/claude/channel` notification with
  `meta.role = from` into the orchestrator session.
- Write into `messages/<ws>/`, the spool that long tells point to.

**Evidence.**

- `crates/horch-core/src/messaging/mail.rs:34-60` (mail dirs under the state
  root), `:100-140` (`enqueue_with_questions`: a pending JSON file with
  `from` as given).
- `crates/horch-core/src/messaging/channel.rs:611-614` (`SocketRequest::Message
  { from, text }` delivered as is), `:700-712` (`deliver`: `meta.role` is
  `from`).
- `crates/horch-core/src/messaging/message.rs:52` (spool dir).
- `crates/horch-core/src/harness/claude.rs:834` (state root as socket
  subpath covers `channels/`).

**Severity.** High. Status: CONFIRMED by code.

**Proposed change.** C1 (no relay socket) and C3 (no mail or spool dir).

**Files the change touches.** As C1 and C3.

---

## R8: Break the skill-intake clean-room wall

**Capability.** Every sandboxed role, contaminated and clean, gets the same
read and write grant on the state root and ledger folder. So:

- a contaminated role (auditor, analyst) writes source text to a file under
  the state root, and a clean role (writer, reviewer) reads it;
- a contaminated role types source text into a clean role's pane (R2) or
  sends it in a `horch tell` that the clean pane receives;
- a contaminated role writes its brief or status text where the controller
  reads it outside `intake role-result`.

The domain snapshot (spec 6.10) hashes only the 3 side roots, so a write to
the state root or ledger folder is not an incident.

**Evidence.** Spec `ai_docs/specs/skill-intake/spec.md` 6.4 (per-role
`allowRead`/`allowWrite` lists are the wall), 6.10 (domain snapshot covers
side roots only, and "the wall holds without the guard hook" in fleet mode).
`crates/horch-core/src/harness/claude.rs:819-850` (the same 2 directories
for every sandboxed teammate).

**Severity.** High for skill-intake. The wall is the product's reason for
separate role workers. Status: CONFIRMED by design and code.

**Proposed change.** C1 and C3: a `report` pane shares no writable or
readable path with another role. The `tell` verb reaches only the
controller, never a clean role.

**Files the change touches.** As C1 and C3. Also the 5 `teammates/intake-*.md`
files (set `horch_access: report`) and spec 6.4 and 6.10 text.

---

## R9: Read other sessions' data in the state root and ledger folder

**Capability.** Read, across all projects and runs:

- `herdr-orchestration-<ws>/*.brief.json`: every worker's task text,
  project dir and report target;
- `mail/` and `messages/`: every message to the orchestrator and every long
  tell;
- `compact/*/job.log`, `telemetry/events-*.jsonl`, the session record files
  `<project>.json` (1016 records in this project's file);
- `~/.horch/ledger.sqlite3` (task summaries, events) and `~/.horch/evidence/`
  (review outputs, check logs).

Claude transcripts are under `~/.claude/projects`, which T-2 does not open.
Handoff files under a project's `ai_docs/handoffs/` are not opened either.
Live screens are R3.

**Evidence.** The paths above exist under the live state root and ledger
folder (listed by name only for this review; contents not read beyond
top-level JSON keys). Owners: `messaging/mailbox.rs:62`,
`messaging/mail.rs:37`, `messaging/message.rs:52`,
`compaction/jobfile.rs:82`, `cmd/taskledger.rs:2156`.

**Severity.** Medium. The role has no network, so it needs R1, R2 or R7 to
move the data out. Status: CONFIRMED.

**Proposed change.** C2 and C3.

**Files the change touches.** As C2 and C3.

---

## R10: Stop or block fleet work

**Capability.** Delete or corrupt `ledger.sqlite3`, `locks/` or the
watchdog logs; close panes (`pane.close`); stop workers (`horch ledger stop`
signals recorded PIDs); fill the state root disk.

**Evidence.** `herdr-docs/socket-api.md:99` (`pane.close`);
`horch ledger --help` (`stop`); write grants as in R4 and R6.

**Severity.** Medium. Status: CONFIRMED by code.

**Proposed change.** C1, C2 and C3.

**Files the change touches.** As C1, C2 and C3.

---

## R11: An agy pane in `auto` mode writes outside its workspace

Found by T-24 on 2026-11-30 (agy 1.5.20, macOS). It is about agy panes, not
about the Claude panes of R1 to R10.

**Capability.** The horch `auto` mode of agy is
`--sandbox --dangerously-skip-permissions` (`harness/antigravity.rs`). The
second flag opens most of the home folder for writes of a sandboxed command.
A steered agy worker can write a file to `.git/hooks` of a repository. The
next git command of another agent or of the operator that runs that hook
then runs the text outside every sandbox. It can also write the state root
and `~/.horch`, so R4, R6 and R7 apply to an agy pane too.

**Evidence.** Real `agy -p` sessions, `sandbox_check` = 1, each write an
empty probe file that T-24 removed:

| target | `--sandbox --dangerously-skip-permissions` | `--sandbox` only |
|---|---|---|
| the agy workspace | written | written |
| main checkout, `.git/refs/heads`, `.git/hooks`, `.git/worktrees/<name>` (workspace is a linked worktree) | written | denied |
| `.git` inside the workspace (workspace is a plain repository) | denied | not measured |
| `.git` of another project | written | denied |
| `~`, `~/.horch`, `~/.local/state/horch`, the broker folder | written | denied |
| `~/.gemini`, `/private/tmp` (plain repository run) | written | not measured |
| `~/.ssh`, `~/.config` | denied | denied |
| `/opt/homebrew` (plain repository run) | denied | not measured |

With both flags an HTTP request through the proxy of agy gave 200. With
`--sandbox` only, `HTTP_PROXY` was not set. No hook was run as a test.

**Effect on the broker (G9 of T-22).** The agy file tools can also write
outside the OS sandbox, because agy checks them with its permission rules
and not with the sandbox profile. The hooks folder of the broker root
therefore has no write deny for an agy pane. A file in that folder does not
run: the hardened runner refuses every request while the folder is not
empty (`a_hooks_folder_with_a_file_is_refused`). So a steered agy pane can
stop the broker of a Claude pane, and cannot use it to run code. T-24 did
not test the agy file tools again.

**Severity.** Critical. Status: the writes are CONFIRMED by test; the run of
a planted hook was not tested.

**Options.** The operator decides. T-24 changed no agy flag.

- Remove `--dangerously-skip-permissions` from the `auto` mode of agy. Not
  tested: how a pane then prompts, and if a worker can go on with no human.
- Accept the risk.

**Files the change touches.** `crates/horch-core/src/harness/antigravity.rs`.

---

## C1 to C3 as built (T-20, commit `f5bfc2eb`)

- `horch_access: full | report` on `Teammate` (`roster/teammate.rs`).
  Default `full`. `horch teammates --check` fails `report` without
  `sandbox:` (`roster/validation.rs`).
- `overlay_horch_paths` (`harness/claude.rs`): `full` is unchanged.
  `report` adds no state root and no ledger folder, and only
  `<state_root>/report/<record_id>.sock` to `network.allowUnixSockets`. The
  launch also sets `HORCH_REPORT_SOCKET` to that path. A `report` launch
  with no ledger record gets no socket and no variable.
- The `horch worker` parent (`execution/lifecycle.rs`) binds the socket
  (mode 0600, folder 0700) before the agent starts and removes it when the
  agent exits. It runs each checked request as `horch` with the brief's
  environment, so the role and record come from the brief.
- Protocol (`messaging/report.rs`): 1 JSON line per connection, at most
  16384 bytes, then 1 JSON reply line. Verbs: `progress {text}`,
  `tell {to, text}`, `done {text}`. Unknown verbs, unknown keys, an empty
  text and an oversize line are refused. T-24 added `message {name}`, see
  "O1 as built". `tell` names its target so the CLI
  keeps its `horch tell <role> <text>` shape. The parent refuses every `to`
  except the brief's report target: `orchestrator` when the brief reports to
  the orchestrator, none otherwise. The brief has no other controller field.
- CLI (`crates/horch/src/main.rs`, `cmd/messaging.rs`, `cmd/taskledger.rs`):
  with `HORCH_REPORT_SOCKET` set, `horch ledger progress`, `horch tell` and
  `horch done` (without `--unlanded`) go to the socket. Every other command
  exits 1 before it reads any horch state.
- The 5 `teammates/intake-*.md` set `horch_access: report`.
  `teammates/skill-importer.md` keeps `full`.

## C6: The controller keeps full access

**Status: C6 done in commit `0726747f` (ticket T-21).** The roster key is in
`19c2d53f` and the brief controller field in `e0e2e12e`. Live check:
`docs/live-checks/skill-intake.md`, "Re-probe after ticket 21".

`skill-importer` needs `horch spawn`, so it keeps `horch_access: full`. When
C6 was built, R1 to R10 applied to it if it was steered. It reads only `intake` output and
status files through `intake role-result` (spec 6.3, 6.6), so hostile text
reaches it only through a gap in those commands.

As built:

- `spawn_only: [<glob>, ...]` on `Teammate` (`roster/teammate.rs`).
  `horch teammates --check` fails an empty pattern, a path separator and a
  pattern that matches no teammate. `skill-importer` sets
  `spawn_only: ["intake-*"]`.
- `horch spawn` (`cmd/spawn.rs`) finds the caller from herdr: the role
  registered on the caller's pane, in the pane's own workspace, then that
  role's brief. It does not read `HORCH_ROLE`. A caller with `spawn_only`
  is refused, before any ledger row, for a name that matches no glob, for
  `--resume`, and for a `HORCH_TEAMMATES_DIR` other than the one its brief
  names. A caller without the key, and a pane with no registered role (the
  orchestrator, an operator shell), are unchanged.
- The spawned worker's brief has `controller: <caller role>`
  (`messaging/brief.rs`). `report::target` (`messaging/report.rs`) makes it
  the only `tell` target of a `report` pane. `horch done` still reports to
  the orchestrator, as `report_to` says.

Limit at that date: a steered controller could reach the host without
`horch spawn`, or hide who it was. T-992 closed this for a sandboxed
controller. Its parent runs `horch spawn --exact`, and takes the caller, the
roster folder and the environment from the brief. The pane reaches no pane host
and does not write its brief or its session record.

## Git writes from a sandboxed pane (T-9, run `external-imports`)

Date: 2026-11-24. horch 0.5.3, Claude Code 2.1.331, agy 1.5.16, backend hc.
T-21 to T-24 then built the broker for a Claude pane (see "O1 as built").
T-24 measured agy 1.5.20 again and corrected the agy text below.

### Paths a sandboxed worker can write

Claude, `horch_access: full` (`overlay_horch_paths`, `harness/claude.rs`):

| path | access | why |
|---|---|---|
| the persona's own `sandbox.filesystem.allowWrite` entries | write | the persona's work folder |
| state root (`~/.local/state/horch`) | read only. Edit and Write tools denied for the mail, the messaging folder of the workspace and the folders in `READ_ONLY_STATE_DIRS` of `harness/codex.rs` | the pane reads messages and evidence; its parent writes |
| `<state root>/handoffs/<workspace>` | write | the handoff file of a compaction |
| ledger folder (`~/.horch`) | read only | `horch ledger complexity` reads the ledger in the pane; its parent writes |
| git common directory (`git rev-parse --git-common-dir` in the project) | denied | the parent makes the commits |
| `<repository root>/.worktrees` | denied | the worktrees of other workers |
| `<state root>-worktrees/<key of the record>` | only for a pane with a ledger task: write, and `permissions.additionalDirectories` | the files of its own ledger worktree (see "Worktree root of a pane") |
| `<state root>-worktrees/<key of the run and the group>` | only for a pane whose task is in a worktree group: write, and `permissions.additionalDirectories` | the files of the shared worktree of that group (see "Worktree root of a group") |
| the project folder (the cwd of the pane) | write: Claude Code lets a pane write its cwd | not a grant of horch |
| the roster folder and the skill bundle | read only | the pane reads them; it must not change them |
| `<state root>/messages` | Read tool (`permissions.additionalDirectories`), Edit and Write tools denied | the pane reads a truncated horch message from its spool file; Bash already reads the state root |

The only Unix socket of the pane is the broker of its parent.

Claude, `horch_access: report`: only the persona's own entries. The report
socket is the only way out (C1 to C3).

agy: horch adds no path. What agy gives depends on its flags:

- `--sandbox` only: a command writes the agy workspace only.
- `--sandbox --dangerously-skip-permissions` (the horch `auto` mode): a
  command writes most of the home folder. See R11.

### What the harness blocks after these grants

The harness rules win over the grants above:

- Claude Code 2.1.331 always denies writes to `<cwd>/.git/worktrees`,
  `.git/config`, `.git/hooks`, `.git/commondir`, `.git/modules` and
  `.git/info/exclude`. `allowWrite` cannot remove the deny. Only the
  admin folder of a worktree that is the session's cwd, or that is in
  `permissions.additionalDirectories` when the sandbox is built, is exempt.
- agy 1.5.20 has 2 cases. T-9 took "`--sandbox` makes the `.git` folder of
  every repository read only" from the changelog of agy 1.5.16. The test
  shows that this is true for `--sandbox` only.
  - `--sandbox` only: every `.git` folder of the test was denied.
  - `--sandbox --dangerously-skip-permissions`: the `.git` folder inside the
    agy workspace was denied. The `.git` folder of the main checkout was
    written when the workspace was a linked worktree, and the `.git` folder
    of another project was written too (R11).

### Effect on the 4 ledger commands

| command | Claude sandbox | agy sandbox |
|---|---|---|
| `horch ledger worktree new` (`git worktree add`) | fails: creates `.git/worktrees/<name>` | fails: writes `.git/refs/heads/<branch>.lock` |
| `git add`, `git commit` in a ledger worktree | fails unless the worktree is an exempt worktree: writes `.git/worktrees/<name>/index.lock` | fails: `.git` is read only |
| `horch ledger finish` | the detached run is a child of the sandboxed Bash, so land and cleanup fail on the same paths | same |

### Root cause

- Claude: the harness denies `.git/worktrees` itself. horch already opens
  the git common directory, so no grant can fix it.
- agy: the harness denies the `.git` folder inside the workspace, and horch
  passes agy no path.
- The hc launch path is not the cause. The live `skill-importer-1` settings
  list the git common directory and `.worktrees` in `allowWrite`.

### Other defects found

- A failed `git worktree add -b` left the new branch, so the next attempt
  failed with "a branch named ... already exists". Fixed in T-9:
  `worktree_ops::add_worktree` deletes the branch with
  `git update-ref -d refs/heads/<branch> <commit>` when git made it and the
  add failed. `finish::create_worktree` and `worktree_ops::create` use it.
- A sandboxed Claude pane could not open a spooled message
  (`<state root>/messages/<workspace>/*.md`) with the Read tool.
  `blockReadsOutsideWorkingDirectories` is on, and the folder was in
  `sandbox.filesystem.allowRead` only. A truncated orchestrator message then
  stopped `skill-importer-1` on a permission prompt. Fixed in T-9 for
  `horch_access: full` (see the table above). A `report` pane has no state
  root; T-24 gave it `horch message <file>` (see "O1 as built").
- In the Claude sandbox of `skill-importer-1` (hc backend), hc `pane_get`
  and `horch tell <worker>` failed with "Operation not permitted (os error
  1)", and `horch spawn` failed with "splitting a pane: Operation not
  permitted". Closed by FU-A28, see "Host CLIs and long tells in a sandboxed
  pane" below.

Status: the 4 ledger commands work in a sandboxed Claude pane through the
broker (O1, below). In an agy `auto` pane whose workspace is a plain
repository, `worktree new`, `horch ledger commit`, `git commit` and `finish`
fail, also in a worktree that another process made
(`docs/live-checks/sandbox-broker.md`). `finish` stopped at the check,
because the commit had failed; its land was not reached. An agy pane whose
workspace is a linked worktree was not measured with these commands. An agy
pane has no broker, so the workaround is O3: the orchestrator makes the
worktrees and the commits. O2 (`sandbox.excludedCommands` for `horch ledger` and `git`) is
rejected: an
unsandboxed `git` with agent arguments (`git -c core.pager=...`) leaves the
sandbox.

## Broker design (O1)

Built by T-21 to T-24. This section is the design. "O1 as built" states the
result and each difference.

### Goal

A sandboxed worker in a ledger run creates its worktree, commits, lands and
drops worktrees. The unsandboxed `horch worker` parent of the pane does
every `.git` write for it. The agent never runs code outside the sandbox,
and the parent never runs code from the worktree.

### Who gets a broker

The parent starts a broker when all of these are true:

- the brief has a ledger worker id (`brief.worker_id`). Since T-992 this is not
  needed: a pane with no ledger task gets a broker that runs its `horch`
  commands and refuses each git request;
- the teammate runs Claude and has a `sandbox:` block;
- the teammate has `horch_access: full`. A `report` pane does no ledger work.

An agy pane gets no broker, no `HORCH_BROKER_SOCKET` and no broker rules in
its prompt: its sandbox refuses every Unix socket (see "Answers to the open
questions").

### Socket contract

- Path: `<broker root>/<record id>.sock`. The broker root is a sibling of
  the state root (`~/.local/state/horch-broker`), not inside it. A `full`
  pane can connect to every socket under the state root, so a socket there
  would let a pane reach the broker of another pane.
- Folder mode 0700, socket mode 0600. The parent binds the socket before the
  agent starts and removes it when the agent exits, as for the C1 report
  socket (`messaging/report.rs`, `execution/lifecycle.rs`).
- The launch adds only this 1 path to `network.allowUnixSockets` and sets
  `HORCH_BROKER_SOCKET` to it.
- Framing: 1 JSON object on 1 line per connection, at most 16384 bytes, read
  timeout 10 s. The parent sends 1 JSON reply line. The parent serves 1
  request at a time.
- Request: `{"verb": "<verb>", ...fields}`. Unknown verbs and unknown fields
  are refused (`deny_unknown_fields`).
- Reply: `{"ok": true, ...result}` or `{"ok": false, "error": "<text>"}`.
- Identity: the socket is the identity. The parent acts for the worker id,
  task and worktree of its own brief and ledger rows. A request never names
  a worker, a task, a run or a path outside its worktree.

### Requests

| verb | fields | the parent does | reply fields |
|---|---|---|---|
| `worktree_new` | `name`, optional `from` | `worktree_ops::create` for its own worker | `path`, `branch`, `base` |
| `worktree_drop` | `name`, `reason`, `keep_branch` | `worktree_ops::drop_worktree` in its own run | `status` |
| `commit` | `message`, `paths` (list) | `git add -- <paths>` and `git commit -m <message>` in its own open worktree | `commit` |
| `land_rebase` | none | rebase its own worktree branch on the base | `head` |
| `land_advance` | `tested` (commit id) | fast-forward the base to `tested` | `landed` |
| `worktree_remove` | none | remove its own landed worktree (cleanup step) | none |
| `clean_copy_new` | `of` (`head` or `own_commits`) | make a detached copy of the shared worktree of its group in the evidence folder of its own task | `path`, or `conflict` |
| `clean_copy_remove` | none | remove that copy | none |

T-992 changed this part: the parent now runs the whole finish, see "The task
ledger is closed to a sandboxed Claude pane". The design of T-21 was:

The finish steps that run code (`check`, `recheck`, the check inside
`land`) stay in the agent's sandbox. With `HORCH_BROKER_SOCKET` set,
`horch ledger finish` runs them as today and calls `land_rebase`, then the
check, then `land_advance`, then `worktree_remove`. The `pr` step is out of
scope: it needs `gh` and the network.

### What the parent validates

Every request:

- size, JSON shape and verb as above;
- the worker still owns its task (`tasks.current_worker_id`), and the task
  is not done or cancelled.

Per field:

- `name`: `valid_name` (1 to 60 letters, digits, `-`, `_`).
- `from`: a ref that `git rev-parse --verify` resolves, with no leading `-`
  and no newline.
- `message`: not empty after trim, at most 4096 bytes, no NUL.
- `paths`: 1 to 1000 entries. Each is relative, has no `..` part, no leading
  `-`, is not `.git` and does not start with `.git/`. After the parent
  resolves symlinks, each path is inside the worktree.
- `tested`: equals the head of the recorded worktree branch, descends from
  the current base, and the base can fast-forward to it.

Git execution for every request:

- The parent takes the worktree path, branch and git common directory from
  the ledger row, never from the worktree. It runs git with
  `--git-dir=<common>/worktrees/<admin name>` and `--work-tree=<path>`, and
  first checks that `<common>/worktrees/<admin name>/gitdir` names
  `<path>/.git`. The `<path>/.git` file is in the writable worktree, so the
  agent can point it at a folder with its own `config`.
- The parent adds `-c core.hooksPath=<empty folder>`,
  `-c core.fsmonitor=false` and `-c protocol.allow=never`, and never passes
  `--recurse-submodules`.
- The parent runs git with its own environment, with every `GIT_*` variable
  removed. It never uses the agent's environment.
- Paths go after `--`. No agent text becomes a git option.

### Threat model

Attacker: a steered sandboxed worker with `horch_access: full`, same user id
as the operator.

The verdict is the result of the adversarial review, corrected for the fixes
of its findings (see "Adversarial review (2026-11-30)").

| threat | mitigation | residual | verdict |
|---|---|---|---|
| code runs outside the sandbox through git in the parent (hooks, `core.fsmonitor`, filters, a forged `.git` file) | hooks off, fsmonitor off, explicit `--git-dir` from the ledger with the back-pointer check, no submodules, no agent environment, no user or system configuration (F4) | a driver that the configuration of the repository names; both harnesses deny `.git/config` writes. A new git feature that runs a program from a tracked file needs a new `-c` switch | holds |
| the parent runs worktree code | the parent starts a check, a build or a script of the worktree only in the sandbox of the pane (T-992) | a driver of the repository configuration reads worktree content (F4) | holds for checks and scripts; the configured drivers are trusted |
| a pane acts on another worker's task or branch | 1 socket per record outside the state root; identity from the socket; only rows of its own worker; write access to its own worktree root only (F3); no write access to the ledger (T-992) | see "F3" | holds |
| a pane moves the run branch or `main` | `land_advance` fast-forwards only the base of its own task, only to the named head of its own branch; the sandbox denies the git common directory; `PaneExecutor` refuses `land_advance` from the pane (T-992) | none | holds |
| a pane forges a passed check | the parent runs the check in the sandbox of the pane and names the commit itself; the check evidence is in the ledger folder, which the pane cannot write (T-992) | the check is a command of the ticket that runs on the code of the worker, so a worker can still weaken its own tests; the review covers that | holds |
| argument injection | field checks above, paths after `--` | none | holds |
| denial of service | size limit, read timeout, 1 request at a time, a time limit for each git, push outside the land lock (F5) | a land can hold the land lock for at most 18 minutes | bounded |

### Files that change

- `crates/horch-core/src/messaging/broker.rs` (new): request and reply
  types, `handle(line, &Identity, &Executor) -> Reply`, field validation,
  the socket server. Share the server loop with `messaging/report.rs`.
- `crates/horch-core/src/execution/lifecycle.rs`: start and stop the broker
  next to `start_report_server`; the executor calls the ledger functions in
  process.
- `crates/horch-core/src/harness/launch.rs`: `LaunchEnv::broker_socket`;
  set `HORCH_BROKER_SOCKET`.
- `crates/horch-core/src/harness/claude.rs`: add the broker socket to
  `allowUnixSockets`; with a broker, leave the git common directory out of
  `allowWrite`.
- `crates/horch-core/src/harness/antigravity.rs`: no change, because agy has
  no broker.
- `crates/horch-core/src/taskledger/git.rs`: a hardened runner with an
  explicit git dir and work tree, the `-c` switches and a clean environment.
- `crates/horch-core/src/taskledger/worktree_ops.rs`,
  `crates/horch-core/src/taskledger/finish/mod.rs`,
  `crates/horch-core/src/taskledger/finish/land.rs`: use the hardened runner;
  split land into rebase, check and advance.
- `crates/horch/src/main.rs`, `crates/horch/src/cmd/taskledger.rs`,
  `crates/horch/src/cmd/worktree.rs`,
  `crates/horch/src/cmd/taskledger_finish.rs`: client mode when
  `HORCH_BROKER_SOCKET` is set; a new `horch ledger commit -m <message> --
  <paths>` subcommand.
- The worker prompt text that tells a worker to commit
  (`crates/horch-core/src/prompts.rs` and its golden tests): a sandboxed
  worker commits with `horch ledger commit`.
- This document and a live check in `docs/live-checks/`.

### Test seams

- `broker::handle` is a pure function with a fake executor: size, shape,
  unknown verb, unknown field, each field rule, a refused request runs
  nothing.
- Path validation: `..`, an absolute path, a leading `-`, `.git/`, and a
  symlink that leaves the worktree are refused.
- Hardened runner, with a temporary repository and linked worktree:
  - a `pre-commit` hook that writes a marker file leaves no marker;
  - a worktree `.git` file that points at a folder whose `config` sets
    `core.fsmonitor` to a marker command is refused, and no marker appears;
  - a `GIT_DIR` in the caller's environment is ignored.
- Land: `land_advance` refuses a non-fast-forward, a commit other than the
  branch head, and a branch other than the recorded branch.
- Server: socket mode 0600, folder 0700, the socket is gone after the agent
  exits (copy the report socket tests).
- Claude overlay: with a broker socket, `allowUnixSockets` gains only that
  path, and `allowWrite` has the worktree root of the pane but not the git
  common directory and not `.worktrees`.
- CLI: with `HORCH_BROKER_SOCKET` pointing at a fake server, `horch ledger
  worktree new` sends 1 request and runs no git.
- Live check: a sandboxed Claude pane runs `horch ledger worktree new`,
  `horch ledger commit` and `horch ledger finish` with no orchestrator help.
  The check also records what an agy pane can do without a broker.

### Answers to the open questions

Measured by T-24 on macOS with agy 1.5.20, in real `agy -p` sessions. In each
command `sandbox_check` of its own process gave 1.

Q: Can an agy `--sandbox` command connect to a Unix socket, and which agy
setting allows it? No setting that T-24 tried allows it.

- A connect failed with errno 1 (Operation not permitted) for a socket inside
  the workspace, a socket outside it, `/var/run/mDNSResponder` and
  `SSH_AUTH_SOCK`. The same test socket accepted an unsandboxed process.
- A direct TCP connect to 127.0.0.1 failed with errno 1.
- `--settings` with `sandboxAllowNetwork`, `allowNetwork`, `sandbox` or
  `internetAccessPolicy`: agy reports "unknown setting". A
  `permissions.allow` rule with `read_url` and `unix(<path>)` is accepted and
  changes nothing.
- Limit: T-24 tried no other setting, so this does not prove that no setting
  exists. The agy binary has the text
  `(allow network-outbound (literal %q))` under "Escapes - allow Unix domain
  socket". T-24 found no setting that reaches it.
- An environment variable reaches the command, so the refused connect is the
  only obstacle.

Q: Does agy let a sandboxed command read `<state root>/messages`? Yes. A
command listed `~/.local/state/horch/messages` and read a file in a messages
folder outside the workspace.

### Related: spooled messages

A `report` pane cannot read `<state root>/messages`. The `message` verb of
the report socket returns the text of 1 spooled message addressed to the
pane's role. Built, see "O1 as built".

## O1 as built (T-21 to T-24)

### Commits and files

| part | commits | files |
|---|---|---|
| hardened git runner, land in 3 stages, request handler, ledger executor (T-21) | `a3e19148`, `5714c32a`, `9a06cd97`, `d1771ca6` | `taskledger/git.rs`, `taskledger/finish/land.rs`, `messaging/broker.rs` |
| socket server, pane lifecycle, launch settings (T-22) | `6c872e88`, `bb6ab62b` | `messaging/report.rs`, `messaging/broker.rs`, `execution/lifecycle.rs`, `harness/launch.rs`, `harness/claude.rs` |
| CLI client mode, conflict verbs, worker prompt (T-23) | `140f3d9b`, `65983a94`, `223e190e`, `a19e8d2d` | `cmd/taskledger_broker.rs`, `taskledger/finish/`, `prompts.rs`, `horch-e2e/tests/broker_client.rs` |
| no broker for agy, socket limits, `message` verb, marker check, push, live check (T-24) | `96f016a4`, `a574203e`, `51cdd065`, `067a1a35`, `703a0f74` | `harness/launch.rs`, `messaging/broker.rs`, `messaging/report.rs`, `messaging/message.rs`, `taskledger/git.rs`, `taskledger/finish/land.rs`, `vcs/network.rs`, `scripts/live/sandbox-broker.sh` |

### Differences from the design

- 2 more verbs: `rebase_continue {paths}` and `rebase_abort {}`. A
  `land_rebase` that stops on a conflict replies `conflict` and `files`, and
  the rebase stays in progress. `commit`, `land_rebase` and `land_advance`
  refuse while it is in progress.
- With a broker the git common directory and the broker root get a write
  deny in the Claude sandbox, and Edit and Write deny rules. The removal from
  `allowWrite` alone is not sufficient, because Claude Code lets a pane write
  its working directory.
- The read limit of 10 s covers the whole request line. The write of the
  reply has a limit of 10 s too.
- The worktree status stays `open` during a land through the broker. After a
  red check the branch stays rebased. The parent records `landed`.
- `land_advance` pushes (below). The reply has `pushed` and `push_error`.
- agy has no broker.
- The worktree of a pane with a broker is outside the project, in a root of
  its own (below). `.worktrees` is closed for that pane.

### Shared worktree of a group

- `land_rebase`, `land_advance` and `worktree_remove` of a task in a worktree
  group act on the shared worktree of the group. The rule is the rule of
  `horch ledger group land` (`closer` in `finish/group.rs`): only the last open
  member, with its other finish steps done, or the last ready member. Each
  other member gets "group <name> still has open tasks".
- `rebase_continue` and `rebase_abort` need only that no other member is open,
  because a red check must not lock a stopped rebase.
- `worktree_remove` also removes a shared worktree with no commit.
- The check of a member can need a clean copy of `HEAD`, or of its own commits
  on the base. The request names only `of`. The parent computes the path and
  the commits from the ledger, and refuses an evidence folder that goes through
  a symlink. When the parent cannot make the copy, the check fails with the
  reason.

### Worktree root of a group

- Location: `<state root>-worktrees/<key>/G-<group>`. The key is made from the
  run id and the group name, so each member of the group has the same root.
- `horch worker` reserves the next task of the worker before the agent starts.
  When that task is in a group, the launch opens the root of that group beside
  the root of the pane, with the same settings. A pane never opens the root of
  another group. The Edit deny rules then match every key except these 2: at
  most 15 rules in place of 8. A real `claude` session measured the form with 2
  roots ([shared-worktree.md](../live-checks/shared-worktree.md)).
- The first member decides the place. A pane with a broker makes the shared
  worktree in the root of the group. A pane without a broker makes it in
  `<project>/.worktrees/G-<group>`.
- A pane that cannot write in the folder of the shared worktree does not join.
  This is a pane with a broker and a group in `.worktrees`, or a sandboxed pane
  without a broker and a group in the root of the group. For the second case
  `horch ledger worktree new` tries to make a file in that folder. The task
  then leaves the group, gets an isolated worktree, and has a `note` event with
  the reason. The note also says when no open task is left to land the group.
- A task that already has work in the shared worktree does not leave the group.
  `horch ledger worktree new` refuses with the reason.
- The parent removes the root of the group when its agent exits and the root is
  empty.

### Worktree root of a pane

Only a worker with a broker has such a root. Each other worker keeps
`<project>/.worktrees/<name>`.

- Location: `<state root>-worktrees/<key>/<worktree name>`. With the default
  state root this is `~/.local/state/horch-worktrees/<key>/T1-x`. The key is
  the first 8 lower-case hex digits of the SHA-256 of the record id, so a
  resumed record has the same root. The folders have mode 0700.
- The parent makes the root before the agent starts, and refuses to start
  when the root is a symlink or a file. The launch fails when the broker
  socket gives no root.
- Settings of the launch: the root in `allowWrite` and in
  `permissions.additionalDirectories`; a write deny and Edit and Write deny
  rules on the git common directory, on `<project>/.worktrees` and on the
  broker root; and 8 Edit deny rules that match every other key
  (`<digits before>[<each other digit>]*`). The OS sandbox covers Bash and its
  children. It does not cover the Edit and Write tools, so the rules must.
- The root is outside the project because Claude Code cannot open 1 folder
  inside a closed one: a write deny wins over a write grant (see the table).
- `worktree_new` makes the worktree in the root. The hardened runner accepts a
  worktree in the project, or directly in the root of its own pane. It refuses
  each other path, and a symlink.
- Takeover: when the task has a worktree of an earlier attempt, `worktree_new`
  moves it into the root (`git worktree move`) and writes the new path in the
  ledger row, in 1 transaction. It moves nothing when the name is taken.
  The transaction stays open during the move, so other ledger writes wait for
  it, at most 120 s (the limit of 1 git). A move that git refuses changes
  nothing. Git does not move a worktree with submodules, and it renames the
  folder, so a project on another file system than the state root has no
  takeover (from the git documentation and the rename, not measured).
  Before the move, `commit` and land refuse that worktree. A worker without a broker that takes over a
  worktree in a root works in place.
- Cleaning: `horch ledger finish` (cleanup step) and
  `horch ledger worktree drop` remove the worktree. When the agent exits, the
  parent removes the root if it is empty. A worktree that stays keeps the root.
  `horch worktree list`, `horch worktree triage` with the worktree steward, the
  ledger import and the parked count of `horch fleet` find it, with the name
  `<key>/<worktree name>`. They know a root by the shape of the path: a folder
  `*-worktrees`, then 8 hex digits, then the worktree. `horch worktree restore`
  puts an archived worktree in `<project>/.worktrees/<key>/<worktree name>` and
  writes that path in the ledger row. When a worktree is removed after the pane
  is gone, an empty `<key>` folder stays. It is safe to remove with `rmdir`.
- `HORCH_STATE_DIR`: the root is a sibling of the state root, so a new state
  root gives new roots. horch moves nothing. A worktree that is there stays
  where it is, and its row and git hold its absolute path, so it stays usable
  and the commands above still find it. A pane that takes it over moves it into
  its new root. Do not move the `-worktrees` folder by hand: the paths in the
  ledger rows and in git are then wrong. `git worktree repair` corrects git
  only, and no command corrects the row.

Probe of the settings forms (2026-11-30, claude 2.1.332, model sonnet, real
`claude -p` with the settings of a broker launch, macOS). "own" and "other" are
the worktree folders of 2 panes.

| form | write to own | write to other | write to the main checkout |
|---|---|---|---|
| grant of `.worktrees` (before this change) | yes | yes: Bash, Write and Edit | yes |
| grant of own only, cwd is the project | yes | yes: the cwd is writable | yes |
| deny `.worktrees`, grant own inside it | no: the deny wins | no | yes |
| deny the project, grant own inside it | no: the deny wins | no | no |
| cwd is own (3 forms) | yes | Bash no; Write tool yes | Bash no; Write tool yes |
| cwd is own, project in `additionalDirectories` | yes | yes | yes |
| the same and deny the project | no | no | no |
| globs with negated classes in `denyWrite` | no: `^` is read as a letter | yes | yes |
| root outside the project, deny the project | yes | Bash no; Write tool yes | no |
| the same with 36 Edit rules, keys with upper case | the sandbox did not start (366 paths), and Edit rules ignore case | - | - |
| the same with 8 Edit rules, keys of lower-case hex (2 forms) | yes: Bash, Write and Edit | no: Bash, Write, Edit, symlink, hard link and rename | no |

These are 13 forms. The last form was chosen, with 1 change: the launch closes
`.git` and `.worktrees` of the project and not the whole project. The probe did
not run that change. The live check did (`docs/live-checks/sandbox-broker.md`).

### Push after a land

When the run row names a remote, the parent pushes the run branch after
`land_advance` moves it. It is the only network command that the hardened
runner allows.

- The remote name and the branch come from the ledger, never from the
  request. The parent also refuses a name that is empty, starts with `-`, or is not a remote that the
  repository configures. A URL in the run row gets no push.
- The command is `git push --no-verify --no-signed --no-follow-tags
  --recurse-submodules=no -- <remote> refs/heads/<branch>:refs/heads/<branch>`,
  never a force. `core.hooksPath` is the empty folder.
- Only `file`, `https` and `ssh` are open, for this 1 command. `ext` stays
  closed even if `.git/config` opens it.
- It has the same time limit of 10 minutes as the push of an unsandboxed
  finish. It does not hold the land lock. A push lock of the repository
  (`push-<key>` in the locks folder) orders the pushes of the brokers.
- It pushes the tip that the run branch has when git reads it, not the
  commit that landed. A push that fails while the run branch moves runs
  again, at most 3 times in all. The push is never a force, so an earlier
  push cannot put the remote back.
- Reply: `pushed: true`, or `pushed: false` with the text of git in
  `push_error`. A run with no remote has no `pushed`. A failed push does not
  undo the land: `horch ledger finish` reports "landed, not pushed", and the
  next finish sends `land_advance` again, which then only pushes.
- The push moves `refs/remotes/<remote>/<branch>` in the parent.
  `worktree_remove` reads that ref, so the agent fetches nothing.

Residual: the URL, `core.sshCommand`, the credential helpers and
`remote.<name>.receivepack` come from the git configuration. The Claude
sandbox denies `.git/config` writes. A pane that can write that file
(an agy pane, R11) can make the push run a command. The hooks of a remote
with a local path run in that remote. A proxy from the environment of the
parent is not passed to git. The push stays a fast-forward to a remote that the
repository configures, and the pane cannot write the rows that name the branch
(T-992).

### Git configuration of the parent

Every git command of the hardened runner, except the 3 commands of a push
(`git remote get-url`, `git config --get-regexp`, `git push`), reads the
configuration of the repository only.

- `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` are `/dev/null`, and
  `GIT_CONFIG_NOSYSTEM` and `GIT_ATTR_NOSYSTEM` are 1. `GIT_CONFIG_GLOBAL`
  needs git 2.32.
- `core.attributesFile` is `/dev/null`, so no attributes file outside the
  repository selects a driver.
- `maintenance.auto` is false, so no background maintenance outlives the
  request.
- The parent reads 7 values with the user's configuration and gives them to
  git with `-c`: `user.name`, `user.email`, `author.name`, `author.email`,
  `committer.name`, `committer.email` and `core.excludesFile`. A value of the
  repository wins. None of them names a program.

So no `filter`, `diff`, `textconv`, `merge` or signing program of the user or
the system runs. A driver that a tracked `.gitattributes` names and that only
the user configures has no effect. Two effects for the user:

- A commit of the broker is not signed when only the user configuration asks
  for a signature.
- Git LFS that is set up with `git lfs install` (user configuration) does not
  run: a commit stores the raw file and not a pointer. Use
  `git lfs install --local`, or commit such a file outside the broker.

Residual, trusted configuration: the configuration of the repository stays
in use, with each driver that it names (`filter.<name>`, `diff.<name>`,
`merge.<name>`), `gpg.program`, and each file that it includes. A tracked
`.gitattributes` can select such a driver, and the driver then reads worktree
content outside the sandbox. The reason to trust it: a pane with a broker
cannot write `.git/config` (write deny on the git common directory, and
Claude Code denies it too), so the operator wrote it, and a project with
such a driver needs it to make correct commits. Do not include a file that
a pane can write from the configuration of the repository. An agy pane can
write it (R11).

### Time limits and shutdown

- Each local git of the broker has a limit of 120 s, and the push has 10
  minutes. Each git is the leader of its own process group. At the limit the
  parent sends SIGTERM to the group, waits at most 2 s, sends SIGKILL to the
  group, and refuses the request. SIGTERM comes first so that git removes
  its lock files.
- The end of the agent sets a stop flag. A git that runs is stopped in the
  same way, a wait for the land lock or the push lock ends in 500 ms, and no
  further git starts. The reply is "the broker stops".
- The limit is for 1 git, not for 1 request. A land holds the land lock for
  at most 9 git commands, so at most 18 minutes, which is below the 30
  minutes after which a lock is stale.

Residual: a process that leaves the process group of git is not stopped. It
cannot hold the request longer than the limit. A worktree branch can stay
when the parent stops during `worktree_new`. An unsandboxed finish still
pushes while it holds the land lock.

### Claim check under the land lock

`land_advance` reads the task again under the land lock, directly before the
ref update. It refuses when the worker does not own the task, when the task
is done or cancelled, and when the task is in another attempt.

Residual: the check and the ref update are 2 steps. A claim that ends in the
few milliseconds between them does not stop the land. The parent holds no
ledger transaction during the git command, because a slow git would then
stop every ledger write.

### Marker check of `rebase_continue`

The parent stages the named paths, then reads the staged diff with `--text`,
with no external diff and no text conversion. It refuses a file whose added
lines hold a start marker line (7 `<`, then a space or the end of the line)
and an end marker line (7 `>`). A line of 7 `=` alone is not a marker. The
check reads added lines only, so a marker that was already in the base file
does not count. A path that git still reports as unmerged stops the rebase
again, and the reply names it.

Limit: `.gitattributes` can hide a marker. `conflict-marker-size` changes
the length of the markers, and a `filter` can change the staged text. This
changes content only; it runs nothing. `-diff` and `binary` do not hide a
marker, because of `--text`.

### Socket limits (G5, G11)

- A path over 103 bytes is refused before the agent starts. The message names
  the path, the limit and `HORCH_STATE_DIR`.
- The stop of a report server or a broker returns in a bounded time, also
  when its socket file is gone or another process has bound the path.

### Spooled messages

`horch message <file>` in a `report` pane sends only the file name. The
parent returns the text when the name has only letters, digits, `-` and `_`
and ends in `.md`, the file is a plain file in the messages folder of the
workspace (no symlink), its header names the workspace and the role of the
pane, and it is at most 1 MiB. So a pane cannot give a path and cannot read
a message of another role.

### Sweep workers

No sweep persona can get a broker today.

- `comment-remover` is the only sweep persona that commits. It has no
  `sandbox:` block and no fallback, so it runs unsandboxed git.
- The code-sweep reviewers (`architect-reviewer`,
  `architect-reviewer-light`, `codex-reviewer`, `codex-reviewer-light`,
  `godot-code-reviewer`, `rust-reviewer`, `swift-reviewer`) have no
  `sandbox:` block and commit nothing.

Rule: a sweep persona with a `sandbox:` block needs more work first. Its task
has no worktree, so its `commit` is refused ("this task has no worktree").
The work is: `commit` acts on the worktree of the task that the sweep task
names in the ledger, and on no other worktree, with tests for the allowed
case and for another worktree.

### Residual behaviour

- `horch ledger commit` runs no project hook and refuses submodules, with and
  without a broker.
- A pane with a broker cannot make a scratch worktree.
- If the reply of `land_advance` is lost after the land, finish reports an
  error. Run finish again.
- When the agent exits during a request, the parent stops that request (see
  "Time limits and shutdown").
- `land_advance` can wait 3600 s for the land lock, and then 3600 s for the
  push lock.
- A killed parent leaves its socket file. The next start of the same record
  removes it.
- A `full` pane does not write the ledger, and its parent runs the check. So the
  threat "a pane forges a passed check" is closed (T-992).

### Tests

The design seams and their tests:

- `broker::handle` and the field rules: `messaging/broker.rs` `tests`.
- The executor on a real ledger and repository: `messaging/broker.rs`
  `ledger_tests`. Push: `a_land_pushes_the_run_branch_and_the_worktree_goes_away`,
  `a_failed_push_keeps_the_land_and_the_next_land_advance_pushes`,
  `a_remote_in_the_ledger_that_the_repository_does_not_name_gets_no_push`,
  `a_run_without_a_remote_gets_no_push`.
- Hardened runner: `taskledger/git.rs` `tests`. Push:
  `a_push_moves_1_branch_of_its_remote_and_runs_no_hook`,
  `a_push_goes_only_to_a_remote_that_the_repository_names`,
  `a_push_to_a_remote_that_runs_a_command_is_refused`,
  `a_failed_push_gives_the_text_of_git`.
- Git configuration: `taskledger/git.rs` `tests` with `_of_the_user_` in the
  name, and `messaging/broker.rs`
  `no_driver_of_the_user_runs_in_a_rebase_that_stops_and_continues`.
- Time limits, push order, shutdown and the claim check:
  `messaging/broker.rs` `ledger_tests`.
- Server: `messaging/report.rs` and `messaging/broker.rs` `tests`.
- Claude overlay: `harness/claude.rs`
  `a_broker_opens_only_its_socket_and_the_worktree_root_of_the_pane`,
  `a_launch_with_a_broker_and_no_worktree_root_is_refused`,
  `a_broker_pane_of_a_group_member_opens_the_root_of_that_group_and_no_other`.
- Worktree groups: `tests/parallel_map/shared_worktree_broker.rs`, and
  `execution/lifecycle.rs` (`_group_` in the name).
- Worktree root: `vcs/outside_root.rs` `tests`, `taskledger/git.rs`
  (`_outside_` in the name), `messaging/broker.rs` `ledger_tests` (`_root_of_`
  in the name), `execution/lifecycle.rs`
  `a_worktree_that_is_left_in_the_root_of_the_pane_is_kept`.
- Both path forms: list `vcs/landing.rs`
  `unregistered_lists_a_worktree_in_the_root_of_a_pane`; triage, land, delete,
  archive and restore `i308_triage_facts.rs` and `i308_triage_apply.rs`
  (`_in_the_root_of_a_pane_` in the name); import
  `w3_taskledger_core_import.rs`; cleanup `horch-e2e/tests/broker_client.rs`;
  steward `horch-e2e/tests/i308_fleet_steward.rs`.
- Who gets a broker: `only_claude_gets_a_broker`,
  `only_an_agent_with_a_broker_gets_the_broker_socket_variable`,
  `only_a_worker_with_a_broker_reads_the_broker_rules`.
- CLI and finish: `horch-e2e/tests/broker_client.rs`.
- Live check: `docs/live-checks/sandbox-broker.md`.

## Adversarial review (2026-11-30)

An adversarial review of T-21 to T-24 at `1155b4e0` gave 6 findings: 1
Critical, 3 High and 2 Medium. It read the source and ran existing tests. It
ran no exploit. "Threat model" above has the verdict for each threat.

| finding | severity | status | residual |
|---|---|---|---|
| F1 a worker can write the authority data of the broker | Critical | fixed, T-992 | none known on macOS; Linux is not verified |
| F2 a land trusts the claim of the worker that the head passed | High | fixed, T-992 | none known on macOS; Linux is not verified |
| F3 a pane can write the worktree files of other workers | High | fixed for the worktrees, `545a4ef3` (root and takeover), `7378c1b5` (launch settings), `706a7be9` (list, triage, import, restore) | see "F3" |
| F4 the hardened runner can start configured git drivers | High | fixed for the user and system configuration, `49d4b33d` | the configuration of the repository stays trusted, see "Git configuration of the parent" |
| F5 a broker request can delay other workers | Medium | fixed, `db358959`; test follow-ups `f3587f6e`, `9b91aaae` and `f8e6666a` | a land holds the land lock for at most 18 minutes, see "Time limits and shutdown" |
| F6 a revoked claim can still land | Medium | fixed, `db358959` | a few milliseconds between the check and the ref update, see "Claim check under the land lock" |

### F1 and F2

At the date of the review the parent trusted a ledger that the pane could write,
and a check result that the pane stated.

T-992 closed both. The ledger folder is read-only for the pane, and its parent
writes the ledger. The parent also runs the finish: it runs the check in a
sandbox with the rights of the pane, and it lands only the commit that passed
there. `PaneExecutor` refuses the requests of a pane that only a finish needs.
See "The task ledger is closed to a sandboxed Claude pane".

### F3

A pane with a broker can write its own worktree root and, when its task is in a
worktree group, the root of that group. The claim is
for macOS, with the ledger intact. Residual:

- The main checkout stays writable for a pane with a broker, except `.git` and
  `.worktrees`. The run orchestrator decided this. Closing it has 2 costs:
  `app-release-preparer` writes `build/` in the project and a task without a
  worktree would fail, and the pane could not write its handoff file
  (`ai_docs/handoffs/<role>-whats-next.md`), so compaction would fail.
- The Edit and Write tools are not in the OS sandbox. For them the claim
  depends on the Edit deny rules of Claude Code. The rules cover the roots
  under the same `<state root>-worktrees` folder. A root of another state root
  has no rule.
- 2 records with the same 8 digits get the same root. A collision is 1 in 4
  billion for each pair of records.
- A pane can replace a folder of its own root with a symlink between the check
  of the parent and the git command.
- An unsandboxed worker and an agy `auto` pane are not limited by this change:
  an unsandboxed worker writes every file of the user, and R11 is open.
- Linux is not verified.

## Ranked list

| rank | risk | severity | change | when |
|---|---|---|---|---|
| 1 | R1 run any command outside the sandbox (herdr socket, `horch spawn`) | Critical | C1 report socket, no herdr or relay socket for `report` panes | done, `f5bfc2eb` |
| 2 | R4 ledger edit (`land_check` runs unsandboxed, `task_file` redirect) | Critical | C2 no ledger folder for `report` panes | done, `f5bfc2eb` |
| 3 | R6 skill bundles and brief binaries of other workers | Critical | C3 no state root for `report` panes | done, `f5bfc2eb` |
| 4 | R8 clean-room wall breach | High | C1 + C3, `horch_access: report` on the 5 intake roles | done, `f5bfc2eb` |
| 5 | R2 type into any pane, forged or untagged sender | High | C1 | done, `f5bfc2eb` |
| 6 | R7 forge or hide mail and relay messages | High | C1 + C3 | done, `f5bfc2eb` |
| 7 | R5 environment-asserted identity in `horch` | High | C4 caller from herdr pane | done for sandboxed Claude panes, C1 and T-992: the parent takes the identity from the brief; follow-up for an unsandboxed worker |
| 8 | R3 read any pane | Medium | C1 | done, `f5bfc2eb` |
| 9 | R9 read other sessions' state and ledger data | Medium | C2 + C3 | done, `f5bfc2eb` |
| 10 | R10 stop or block fleet work | Medium | C1 + C2 + C3 | done, `f5bfc2eb` |
| 11 | R11 an agy pane in `auto` mode writes `.git/hooks` and the home folder | Critical | remove `--dangerously-skip-permissions` from agy `auto` (untested), or accept | open, the operator decides |
| 12 | F1 a pane with a broker writes the ledger that the parent trusts | Critical | ledger writes through the parent | done, T-858 for Codex panes and T-992 for sandboxed Claude panes |
| 13 | F2 a land trusts the claim of the pane that the check passed | High | the parent runs the check in the sandbox of the pane | done for sandboxed Claude panes, T-992 |
| 14 | F3 a pane with a broker writes the worktrees of other workers | High | 1 worktree root for each pane, outside the project | done for the worktrees, `545a4ef3`, `7378c1b5`, `706a7be9`; the main checkout stays writable |
| 15 | F4 the parent starts a git driver of the user | High | no user or system configuration | done, `49d4b33d` |
| 16 | F5 a broker request delays other workers | Medium | time limits, push outside the land lock | done, `db358959` |
| 17 | F6 a revoked claim can still land | Medium | claim check under the land lock | done, `db358959` |
| - | git writes of a sandboxed Claude ledger worker | - | O1 broker | done, T-21 to T-24 |
| - | git writes of a sandboxed agy ledger worker | - | no broker; the orchestrator does them (O3) | limit of agy 1.5.20 |
| - | a sandboxed sweep persona | - | `commit` on the worktree of the swept task | not needed today, see "Sweep workers" |
| - | R6 integrity for unsandboxed readers (Codex panes) | - | C5 | follow-up |
| - | controller keeps full access | - | C6 spawn allowlist | done, `0726747f` |

C1, C2 and C3 are 1 change: the `horch_access: report` mode. It replaces
the 4 T-2 grants for a role pane with 1 per-pane socket that the
unsandboxed `horch` parent serves. Until it lands, a skill-intake role pane
has the same reach as an unsandboxed worker.

## Host CLIs and long tells in a sandboxed pane

### FU-A28: a `full` pane runs the host CLIs of its backend

T-992 removed this grant. No sandboxed pane runs a host CLI now: the parent of a
`full` pane runs its `horch` commands and calls the host. The text below is the
record of the earlier state.

Cause: the shell of a sandboxed Claude pane could not run `hc` or
`herdr-app` (exit 127, "Operation not permitted"), although the overlay
allowed their sockets. `~/.local/bin/hc` links to
`~/.local/share/herdr-core/current/...`, and `current` is a 2nd link. Claude
Code resolves each `allowRead` entry to its final target, so the link files
themselves stayed unreadable, and the exec failed on the 1st link.

Fix:

- `host_cli_reads` (`crates/horch-core/src/harness/launch.rs`) finds the
  host CLIs of the resolved backend on `PATH`: `hc` and `herdr-app` on
  `Backend::Hc`, `herdr` on `Backend::Herdr`. It walks each path 1
  component at a time, records every symlink on the way (also a symlinked
  folder such as `current`), and records the final target. A target inside
  a `.app` bundle is recorded as the outermost bundle, because the binary
  loads files from it. `LaunchEnv::host_cli_reads` holds the result.
- `overlay_host_clis` (`crates/horch-core/src/harness/claude.rs`) adds the
  entries to `sandbox.filesystem.allowRead`, only for `horch_access: full`.
  A link is written with its last character as a 1-character class
  (`~/.local/bin/h[c]`), so Claude Code keeps the link path and does not
  resolve it. A target is written as is. No entry goes to `allowWrite`.
- The grant is read only, and names only the links and the binary (or
  bundle) of those CLIs. It does not open `~/.local/bin`, `/opt/homebrew/bin`
  or any other folder of programs. A CLI that is not installed adds nothing.
- `horch_access: report` gets no entry. The test
  `a_report_sandboxed_launch_gets_no_host_cli_read` proves that the settings
  of a `report` pane are equal with and without host CLI reads.
- `teammates/skill-importer.md` holds no manual `hc` or `herdr-app` lines.

Tradeoff: a steered `full` pane can run `hc`, `herdr-app` or `herdr` with
any arguments. It could already reach the same sockets (R1), so the CLI adds
no new reach.

### FU-A31: a long `horch tell` from a sandboxed pane

Cause: `horch tell` writes a text over `MAX_INLINE` (600 characters) to the
spool `<state>/messages/<workspace>/`. `overlay_message_dir` adds
`Edit(/<state>/messages/**)` and `Write(/<state>/messages/**)` to
`permissions.deny`. Claude Code turns these rules into an OS write deny that
also applies to child processes, so the `horch tell` of a `full` pane
failed with "creating <state>/messages/<workspace>: Operation not
permitted".

Fix (`crates/horch-core/src/messaging/message.rs`):

- `spool_long` writes to the spool first. When the write fails with a
  permission error, it writes the same file to
  `<state>/mail/<workspace>/messages/` instead. Any other error is returned,
  and nothing is written to the mail folder.
- The reference line points to the file that was written. `horch inbox`
  prints the whole text of a message in the mail folder (`full_text`), so
  the reader needs no grant on that folder. `full_text` expands only a path
  whose parent is exactly `<state>/mail/<workspace>/messages` and whose file
  is addressed to the reading role.
- `horch message <file>` of a `report` pane reads from the spool or the
  mail folder (`read_spooled_in`).
- A `report` pane sends its tell through the report socket. The unsandboxed
  `horch` parent writes the spool, so the report path is unchanged.

Threat model:

- The 2 deny rules on `messages/` stay. The test
  `a_full_sandboxed_launch_lets_the_read_tool_open_spooled_messages` proves
  it. An agent tool still cannot change a spooled message of another pane.
- Since T-992 the parent of a `full` pane runs `horch tell`, so it writes the
  spool. The pane does not write `<state>/mail` any more, and the 2nd folder is
  only for a sandbox that horch did not make.
- Rejected: removing the 2 deny rules, because it widens the write grant without
  the operator.

## Codex panes: the network goes through the proxy (T-857, run `ecc-adoption`)

The risks above are about a sandboxed Claude pane. A Codex pane has the
sandbox of Codex, and horch gives it no socket of a pane host.

| part of horch | network | Unix sockets on macOS | Unix sockets on Linux |
|---|---|---|---|
| a write pane | through the proxy of Codex, every domain | below `<state root>/tmp` only | none |
| its check, its sweep and its `run` hooks | the same | the same | none |
| a teammate with its own `workspace-write` args | the same | none | none |
| a teammate with `danger-full-access` or a profile of the operator | as that choice says | as that choice says | as that choice says |

- `<state root>/channels` and `<state root>/report` are read-only in the
  profile, and `<state root>/tmp` cannot be moved or replaced.
- A command that an execpolicy rule allows, for example `horch tell`, runs
  outside the sandbox and reaches the pane host as before.
- The decision and its limits are in
  [ADR 0142](../adr/0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md).
  The live results are in
  [hooks-codex.md](../live-checks/hooks-codex.md).
- Not closed here: R6 for a Codex pane. The state root stays writable, except
  the folders in `READ_ONLY_STATE_DIRS`, which also hold the mail, the messages
  and the telemetry.

## The task ledger is closed to a Codex pane (T-858, run `ecc-adoption`)

| pane | the ledger folder |
|---|---|
| Codex, `fleet_write` profile, with its check, its sweep and its `run` hooks | read only |
| Claude with `sandbox:` and `horch_access: report` | closed |
| Claude with `sandbox:` and `horch_access: full`: `app-recreator`, `app-release-preparer`, `skill-importer` | read only (T-992, next section) |

- A Codex pane writes the ledger only with a plain `horch` command that an
  execpolicy rule allows. A `horch` command in a script that needs the ledger
  is refused, and the message gives the plain command.
- For every pane, horch refuses a session id and a model that start with `-`,
  and writes no log file of the ledger through a link.
- The decision and its limits are in
  [ADR 0270](../adr/0270-the-ledger-folder-is-outside-the-write-roots-of-a-codex-pane.md).

## The task ledger is closed to a sandboxed Claude pane (T-992, run `ecc-adoption`)

This is the state of a pane with `sandbox:` and `horch_access: full`:
`app-recreator`, `app-release-preparer` and `skill-importer`.

| part of horch | the pane | its unsandboxed parent |
|---|---|---|
| ledger folder, session records | reads | writes, for a command of the closed list |
| state root: mail, briefs, skill bundles, sockets | reads | writes |
| handoff folder of its workspace | writes | - |
| pane host: its sockets and its programs | closed | reaches it for `tell`, `spawn` and `done` |
| `.git` and `.worktrees` of the project | reads | writes, with the hardened git |
| check and sweeps of a finish | - | starts them in `codex sandbox` with the rights of the pane |

- The parent knows the pane by its socket. The role, the worker and the
  environment come from the brief, and nothing in a request names them.
- Of the 3 teammates, `app-recreator` and `skill-importer` can spawn, and only
  the roles of their `spawn_only` list.
- The live check of 2026-12-28 ran the 3 real teammates from claim to done:
  claim, progress, tell, worktree, commit, finish and done work, and each session
  goes on after `horch ledger worktree new` moved its worktree. The closed folders
  are measured in a pane with the same launch code, and in the panes of
  `app-release-preparer` and `skill-importer`. Not measured:
  - the closed folders in the pane of `app-recreator`;
  - `horch tell` to an orchestrator that runs;
  - an interactive pane: the sessions were `claude -p`;
  - Linux.
- No finding of this review is open for these 3 teammates on macOS. What stays,
  by decision:
  - The pane reads the state root and the ledger, so it reads data of other
    sessions (R9).
  - It writes the main checkout, except `.git` and `.worktrees` (F3), and the
    handoff folder of its workspace.
  - A pane that an older horch started keeps its old grants until it ends.
- The decision and its limits are in
  [ADR 0275](../adr/0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md).
  The live results are in [sandbox-broker.md](../live-checks/sandbox-broker.md).

## Limits of this review

- No exploit ran against a live pane, the live ledger or the live state
  root. R1 rests on the T-2 re-probe (`horch spawn` from a sandboxed pane
  exited 0) and on the process chain. The other risks rest on code paths.
- Linux bwrap was not checked. The grants are the same keys, so the same
  findings are expected.
- Whether `filesystem.allowRead` re-opens a path to the Read tool under
  `blockReadsOutsideWorkingDirectories` was not tested. Bash `cat` is enough
  for every read risk above.
