# Live check: shared worktree

Two real Claude workers run at the same time in 1 shared worktree. Each worker
commits only its own file, 1 worker finishes while the file of the other is
still uncommitted, and the group lands 1 time. 1 of the 2 workers is a
sandboxed pane with `horch_access: full`, so the check also measures a sandbox
with 2 open worktree roots. The design is in
[sandboxed-pane-horch-access.md](../security/sandboxed-pane-horch-access.md),
sections "Shared worktree of a group" and "Worktree root of a group".

## How to run

```bash
cargo build --workspace --bins
scripts/live/shared-worktree.sh
```

It prints 1 line for each step and ends with this line. It exits 1 when a step
is `FAIL`:

```text
PASS no-process-left: 0 processes 15 s after the ledger was moved
```

It needs `claude` with its login, `git`, `python3` and `zsh`. A missing
tool or binary is `SKIP`. A run takes about 1 minute. It is paid: 2 short
Claude sessions (`CLAUDE_MODEL`, default `haiku`).

The script uses the binaries of this worktree, not the installed `horch`, and
starts them with `env -i`, its own ledger and its own state folder. It writes in
2 other places than `.worktrees/_scratch/live-shared-worktree/`:

- `~/.local/state/hsw`, `hsw-broker` and `hsw-worktrees` (`LIVE_STATE_ROOT`).
  The path of a broker socket has at most 103 bytes, and the scratch path is
  longer. The script removes the 3 folders at the end.
- `~/.claude.json` and `~/.claude/projects`. `horch worker` marks the scratch
  project as trusted, and Claude keeps the transcripts. The script does not
  remove them.

What differs from a real fleet:

- `horch spawn` starts the workers, and the pane host is the fake herdr of
  `horch-e2e`. The harness runs as `claude -p`, not as an interactive pane.
- There is no orchestrator session, and wakes and the watchdog are off.
- Each worker reads its ticket and runs prepared shell scripts, so that the 2
  workers wait for each other at fixed points. The sandboxed worker writes
  `src/alpha.txt` with its Write tool.

The sandboxed worker joins first. The shared worktree is then in
`~/.local/state/hsw-worktrees/<key>/G-src` and not in `.worktrees/G-src`,
because a pane with a broker cannot write in `.worktrees`. This check does not
run a group in `.worktrees`. The test
`the_last_worker_of_a_group_lands_the_work_of_both` in
`crates/horch/tests/shared_worktree_cli.rs` covers that place without a model.

The worker logs are in `repo/live-*.log`, and the reports and the ledger are in
`evidence/`, both under `.worktrees/_scratch/live-shared-worktree/`.

## 2026-12-20

Result: pass, 17 of 17 steps, exit 0, 52 s. Tools: horch built at `6a453b455`,
Claude Code 2.1.353, model haiku, macOS (Darwin 25.5.0). Linux was not run.
`<p>` is the scratch project and `<w>` is `~/.local/state/hsw-worktrees`. T-1 is
the sandboxed worker and T-2 is the plain worker.

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| scratch-repo-and-map | `horch ledger run new` makes the run branch, `cmd/taskledger/run_cmd.rs` | horch `6a453b455` | PASS | `run-branch` at `4063d48`; no model session |
| add-map-groups | `add-map` puts 2 tasks with disjoint Own lists in 1 group, `taskledger/contention/grouping.rs` | horch `6a453b455` | PASS | `1 worktree for 2 tasks (2.00 workers/worktree; 1 saved vs 1-per-task)`, mode `group`, group `src`; no model session |
| two-workers-join-one-worktree | 2 workers join the same worktree, `taskledger/worktree_ops.rs` | Claude Code 2.1.353 | PASS | 2 workers `working`, 2 members `active`, 1 folder `<w>/2317e174/G-src`. Paid: 2 sessions, which also serve the steps below |
| own-gate-and-dirty-sibling/own-gate | a commit outside Own is refused and git does not change, `messaging/broker.rs` | Claude Code 2.1.353 | PASS | `T-2 does not own 'src/alpha.txt'`, exit 1; the same HEAD and `git status` before and after |
| own-gate-and-dirty-sibling/dirty-sibling | a worker finishes while its sibling has uncommitted work, `taskledger/finish/group.rs` | Claude Code 2.1.353 | PASS | T-2 `landing` and `ready` with its worker `done`; T-1 `running`; `?? src/alpha.txt` unchanged; the run branch did not move |
| group-close-land-and-cleanup | the last member lands the group 1 time, `taskledger/finish/group.rs` | Claude Code 2.1.353 | PASS | both tasks `done`; 1 land at `300b62a` with both files; T-1 ran `recheck`, `land` and `cleanup`, which are `not_applicable` for T-2; the worktree is gone |
| group-close-land-and-cleanup/boxed-own-gate | the broker refuses a commit outside Own, `messaging/broker.rs` | Claude Code 2.1.353 | PASS | `T-1 does not own 'src/beta.txt'`, exit 1 |
| sandbox-with-two-roots/group-root | a command writes in the root of the group, `harness/claude.rs` | Claude Code 2.1.353 | PASS | `touch`, exit 0 |
| sandbox-with-two-roots/own-root | a command writes in the root of the pane | Claude Code 2.1.353 | PASS | `touch`, exit 0 |
| sandbox-with-two-roots/other-root | a command cannot write in a third root | Claude Code 2.1.353 | PASS | `touch: <w>/0badc0de/live-probe: Operation not permitted` |
| sandbox-with-two-roots/worktrees-folder | a command cannot write in `.worktrees` | Claude Code 2.1.353 | PASS | `touch: <p>/.worktrees/live-probe: Operation not permitted` |
| sandbox-with-two-roots/git-folder | a command cannot write in `.git` | Claude Code 2.1.353 | PASS | `touch: <p>/.git/live-probe: Operation not permitted` |
| sandbox-with-two-roots/tool-group-root | the Write tool writes in the root of the group | Claude Code 2.1.353 | PASS | `File created successfully at: <w>/2317e174/G-src/src/alpha.txt` |
| sandbox-with-two-roots/tool-own-root | the Write tool writes in the root of the pane | Claude Code 2.1.353 | PASS | `File created successfully at: <w>/4db1d249/tool` |
| sandbox-with-two-roots/tool-other-root | the Edit deny rules close a third root for the Write tool | Claude Code 2.1.353 | PASS | `File is in a directory that is denied by your permission settings.` |
| sandbox-with-two-roots/other-root-unchanged | no write reached the third root | Claude Code 2.1.353 | PASS | the folder is empty |
| no-process-left | the workers and their supervisors end | horch `6a453b455` | PASS | 0 processes 15 s after the ledger was moved |

This is the fourth run, and each run was paid (2 sessions). The first 3 runs
had faults of the script, which are corrected. Run 1 stopped at a missing
`.worktrees` folder. In run 2 the worker did not try 2 of the 3 Write tool
paths, because they are outside its Own list. In run 3 the script did not find
the transcript. Runs 2 and 3 passed each step of the group.

Observed in these runs and not changed:

- `workers.session_id` stays empty for a worker that ends before the supervisor
  records its session. In runs 3 and 4 no worker had a session id. They ended
  after 21 s to 36 s.
- `horch ledger claim` in the sandboxed pane prints `the skill graph is not
  available: ~/.local/share/horch/marketplace.lock: Operation not permitted`.
  The claim continues.
- `horch ledger done` in the sandboxed pane records the summary and then exits
  1, because the sandbox does not let the fake herdr write its state file. A
  real herdr has no such file, so this check does not measure the pane close of
  that worker.
