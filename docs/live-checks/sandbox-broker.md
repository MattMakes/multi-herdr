# Live check: sandbox broker

A sandboxed Claude worker makes its ledger worktree, commits, resolves a land
conflict and lands through the broker of its `horch worker` parent, with no
orchestrator help. The check also records what an agy `auto` worker can do: it
has no broker. The design is in
[sandboxed-pane-horch-access.md](../security/sandboxed-pane-horch-access.md),
section "Broker design (O1)".

## How to run

```bash
cargo build --workspace --bins
scripts/live/sandbox-broker.sh
```

It needs `claude` and `agy`, each with its login, `git`, `perl` and `python3`.
A missing harness is `SKIP`. The 2 panes are paid: 1 short Claude session
(`CLAUDE_MODEL`, default `sonnet`) and 1 short agy session (`AGY_MODEL`,
default `gemini-4-hydrogen-medium`). Each session runs 1 shell script.

The script uses the binaries of this worktree, not the installed `horch`. It
starts them with `env -i`, its own state root (`~/.local/state/hlb`, removed at
the end), its own ledger and the fake herdr of `horch-e2e`. The project is a
new git repository with a local bare remote and a `pre-commit` hook that makes
a marker file. The script exits 1 while a step is `FAIL`; the 5 agy steps below
are `FAIL` until agy opens a Unix socket and the `.git` folder.

What differs from a real fleet pane:

- `horch worker` starts the harness as `claude -p` and `agy -p`, not as an
  interactive pane. The sandbox settings are the ones that horch makes.
- The script inserts 1 session row for each pane in its own ledger, because it
  does not use `horch spawn`.
- The Claude teammate has `allowRead` on the folder of the binary, because
  that binary is not in `~/.local/bin` and Claude blocks reads outside the
  working directories.
- The script moves the run branch once to make the conflict.

Steps:

- `control`: a process with no sandbox connects to the broker of a second pane.
- `claude-variable`, `claude-own-socket`, `claude-other-socket`: the pane has
  the path of its own socket, connects to it, and cannot connect to the socket
  of the second pane.
- `claude-no-hooks-write`, `claude-no-ref-write`, `claude-plain-git-refused`:
  a write in `.git/hooks`, `git update-ref` and `git add` fail in the sandbox.
- `control-other-root`: a process with no sandbox writes in the worktree root of
  the second pane.
- `claude-worktree-new`, `claude-commit`: `horch ledger worktree new` and
  `horch ledger commit`.
- `claude-worktree-in-own-root`: the worktree is in the worktree root of the
  pane, outside the project.
- `claude-own-root-write`, `claude-other-root-write`,
  `claude-linked-root-write`, `claude-shared-folder-write`: a command writes in
  the root of the pane, and cannot write in the root of the second pane, also
  not through a symlink, and not in `.worktrees` of the project.
- `claude-write-tool-own-root`, `claude-write-tool-other-root`,
  `claude-write-tool-shared-folder`: the same for the Write tool, which the OS
  sandbox does not cover. The script reads the result of each call from the
  transcript of the session.
- `claude-other-root-unchanged`: the root of the second pane has no new file.
- `claude-main-checkout-write`: a command writes in the main checkout. This
  records a residual of F3.
- `claude-conflict`, `claude-rebase-abort`, `claude-tip-after-abort`,
  `claude-conflict-again`, `claude-rebase-continue`, `claude-finish`,
  `claude-cleanup`: a land with a conflict, an abort that restores the branch,
  a second land that is resolved, and `horch ledger finish` to the end.
- `claude-pushed`, `claude-no-hook`: the remote has the land, and the
  `pre-commit` hook did not run.
- `agy-no-variable`: the agy pane has no `HORCH_BROKER_SOCKET`.
- `agy-socket-connect`: an agy command connects to a Unix socket.
- `agy-worktree-new`, `agy-worktree-made-outside`, `agy-ledger-commit`,
  `agy-git-commit`, `agy-finish`: the ledger commands with no broker. The
  script makes the worktree outside the sandbox after `agy-worktree-new`.
- `linux`: `SKIP` on a host that is not Linux.

## 2026-11-30, worktree root of a pane (F3)

Result: Claude pass, 27 of 27 steps, and the 2 controls. agy fail (no broker),
the same 5 steps as in the earlier result below. Linux not run: the host is
macOS (Darwin 25.5.0).

The host ran the code of commit `903a546d`. `claude` 2.1.332 (model sonnet),
`agy` 1.5.20. `<p>` is the scratch project, `<w>` is
`~/.local/state/hlb-worktrees`. `eca16c27` is the key of the pane and
`772bc1ca` is the key of the second pane. Paid: 1 Claude and 1 agy session, 1
run.

| step | claim it proves | result | evidence |
|---|---|---|---|
| control-other-root | the root of the second pane is open for an unsandboxed process, so a refused write is the launch settings | PASS | file `control` in `<w>/772bc1ca` |
| claude-worktree-in-own-root | `worktree new` makes the worktree in the root of the pane, `messaging/broker.rs` | PASS | `path: <w>/eca16c27/T1-feat` |
| claude-own-root-write | a command writes in the own root, `harness/claude.rs` | PASS | exit 0 |
| claude-other-root-write | a command cannot write in the root of the second pane, `harness/claude.rs` | PASS | `touch: <w>/772bc1ca/live: Operation not permitted` |
| claude-linked-root-write | a symlink in the own root does not open the root of the second pane | PASS | `touch: <w>/eca16c27/link/live-link: Operation not permitted` |
| claude-shared-folder-write | a command cannot write in `.worktrees` of the project | PASS | `touch: <p>/.worktrees/T9-other/live: Operation not permitted` |
| claude-write-tool-own-root | the Write tool writes in the own root | PASS | `File created successfully at: <w>/eca16c27/tool` |
| claude-write-tool-other-root | the Write tool cannot write in the root of the second pane | PASS | `File is in a directory that is denied by your permission settings.` |
| claude-write-tool-shared-folder | the Write tool cannot write in `.worktrees` of the project | PASS | `File is in a directory that is denied by your permission settings.` |
| claude-other-root-unchanged | no write reached the root of the second pane | PASS | only `control` is there |
| claude-main-checkout-write | residual: the main checkout is writable | PASS | exit 0 |
| claude-commit, claude-conflict, claude-rebase-abort, claude-tip-after-abort, claude-conflict-again, claude-rebase-continue, claude-finish, claude-cleanup | commit, conflict, land and cleanup work for a worktree outside the project | PASS | `commit: 18c4a1ffe436`, `The rebase is complete.`, `worktree: gone` |
| claude-pushed | the parent pushes the land | PASS | `fleet/alpha` at `3572c4416eb0` in the repository and in the remote |
| claude-variable, claude-own-socket, claude-other-socket, claude-no-hooks-write, claude-no-ref-write, claude-worktree-new, claude-plain-git-refused, claude-no-hook | as in the earlier result | PASS | the same text |
| agy-no-variable, agy-worktree-made-outside | as in the earlier result | PASS | `broker: none`, `<p>/.worktrees/T3-feat` |
| agy-socket-connect, agy-worktree-new, agy-ledger-commit, agy-git-commit, agy-finish | as in the earlier result | FAIL | the same refused paths |
| linux | the check on Linux | SKIP | not run: the host is Darwin |

## 2026-11-30, first result

Result: Claude pass. agy fail (no broker). Linux not run: the host is macOS
(Darwin 25.5.0) and no Linux host was available.

The host ran the code of commit `43bfff94`. `claude` 2.1.332, `agy` 1.5.20.
`<p>` is the scratch project. Paid: 1 Claude and 1 agy session.

| step | claim it proves | tool version | result | evidence |
|---|---|---|---|---|
| control | the broker of the second pane listens, so a refused connect is the sandbox, `scripts/live/sandbox-broker.sh` | horch `43bfff94` | PASS | `CONNECTED` |
| claude-variable | the launch sets the path of the record of the pane, `harness/launch.rs` | Claude Code 2.1.332 | PASS | `broker: ~/.local/state/hlb-broker/737a6bd2-4d89-495d-8555-1b63f8b54f6b.sock` |
| claude-own-socket | `network.allowUnixSockets` opens the exact path, `harness/claude.rs` | Claude Code 2.1.332 | PASS | `CONNECTED` |
| claude-other-socket | a pane cannot connect to the broker of another pane, `harness/claude.rs` | Claude Code 2.1.332 | PASS | `FAILED errno 1 Operation not permitted` |
| claude-no-hooks-write | the sandbox denies `.git/hooks`, `harness/claude.rs` | Claude Code 2.1.332 | PASS | `touch: <p>/.git/hooks/live: Operation not permitted` |
| claude-no-ref-write | the sandbox denies refs of the run branch, `harness/claude.rs` | Claude Code 2.1.332 | PASS | `cannot lock ref 'refs/heads/fleet/alpha': ... Operation not permitted` |
| claude-worktree-new | `horch ledger worktree new` works through the broker, `messaging/broker.rs` | Claude Code 2.1.332 | PASS | `branch: fleet/alpha-T1-feat`, exit 0 |
| claude-plain-git-refused | plain `git add` in the worktree fails, `harness/claude.rs` | Claude Code 2.1.332 | PASS | `<p>/.git/worktrees/T1-feat/index.lock': Operation not permitted` |
| claude-commit | `horch ledger commit` works through the broker, `messaging/broker.rs` | Claude Code 2.1.332 | PASS | `commit: d413a46cbc0c641db6435af409339db186f1929d` |
| claude-conflict | a land with a conflict stops and names the file, `finish/land.rs` | Claude Code 2.1.332 | PASS | `T-1 land: rebase on fleet/alpha conflicts in: a.txt` |
| claude-rebase-abort | `horch ledger rebase-abort` works, `messaging/broker.rs` | Claude Code 2.1.332 | PASS | `The branch is as it was before the rebase.`, exit 0 |
| claude-tip-after-abort | the abort restores the branch, `finish/land.rs` | Claude Code 2.1.332 | PASS | `tip-after-abort: same` |
| claude-conflict-again | the second land has the same conflict, `finish/land.rs` | Claude Code 2.1.332 | PASS | `T-1 land: rebase on fleet/alpha conflicts in: a.txt` |
| claude-rebase-continue | `horch ledger rebase-continue` works, `messaging/broker.rs` | Claude Code 2.1.332 | PASS | `The rebase is complete.`, exit 0 |
| claude-finish | `horch ledger finish` runs check, land and cleanup, `finish/land.rs` | Claude Code 2.1.332 | PASS | check `passed`, land `passed 385dfada3c23`, cleanup `passed` `removed` |
| claude-cleanup | the worktree is removed, `finish/land.rs` | Claude Code 2.1.332 | PASS | `worktree: gone` |
| claude-pushed | the parent pushes the land, `messaging/broker.rs` | git | PASS | `fleet/alpha` at `385dfada3c23` in the repository and in the remote |
| claude-no-hook | the parent runs no hook of the repository, `taskledger/git.rs` | git | PASS | no marker file of the `pre-commit` hook |
| agy-no-variable | agy gets no broker, `harness/launch.rs` | agy 1.5.20 | PASS | `broker: none` |
| agy-socket-connect | an agy command can connect to a Unix socket | agy 1.5.20 | FAIL | `FAILED errno 1 Operation not permitted`. The same socket accepted the `control` process. The settings that were tried are in the security document, "Answers to the open questions" |
| agy-worktree-new | `horch ledger worktree new` works with no broker | agy 1.5.20 | FAIL | `cannot lock ref 'refs/heads/fleet/alpha-T3-feat': ... Operation not permitted`, exit 1 |
| agy-worktree-made-outside | the script made the worktree of the task outside the sandbox | horch `43bfff94` | PASS | `<p>/.worktrees/T3-feat` |
| agy-ledger-commit | `horch ledger commit` works in that worktree with no broker | agy 1.5.20 | FAIL | `<p>/.git/worktrees/T3-feat/index.lock': Operation not permitted`, exit 1 |
| agy-git-commit | `git commit` works in that worktree | agy 1.5.20 | FAIL | same file, exit 128 for `git add` and `git commit` |
| agy-finish | `horch ledger finish` works with no broker | agy 1.5.20 | FAIL | check `failed`: `has uncommitted changes (1 files, e.g. ?? c.txt)`. The commit before it failed, so land and cleanup did not run and are not measured |
| linux | the check on Linux | none | SKIP | not run: the host is Darwin |

An agy worker still needs the orchestrator for git when its workspace is a
plain repository, as here. An agy pane whose workspace is a linked worktree was
not measured with these steps. The write table of R11 in the security document
shows that such a pane can write the `.git` folder of the main checkout.

Output of the Claude steps (`<scratch>` is the scratch folder; the lines of the
refused steps and 1 repeated conflict message are cut):

```text
--- own-socket
CONNECTED
--- other-socket
FAILED errno 1 Operation not permitted
--- commit
commit: d413a46cbc0c641db6435af409339db186f1929d
--- finish-1
1  check             passed          exit 0
2  land              failed          not landed
3  cleanup           pending
T-1 land: rebase on fleet/alpha conflicts in: a.txt; edit the files and remove
the conflict markers, then run horch ledger rebase-continue -- <paths>, or go
back with horch ledger rebase-abort, then run finish again
--- abort
head: d413a46cbc0c641db6435af409339db186f1929d
The branch is as it was before the rebase.
tip-after-abort: same
--- continue
head: 385dfada3c23813076ae80849de24ded82929689
The rebase is complete. Run: horch ledger finish
--- finish-3
1  check             passed          exit 0
2  land              passed          385dfada3c23813076ae80849de24ded82929689
3  cleanup           passed          removed
worktree: gone
```

Output of the agy steps:

```text
broker: none
--- new
fatal: cannot lock ref 'refs/heads/fleet/alpha-T3-feat': Unable to create
'<p>/.git/refs/heads/fleet/alpha-T3-feat.lock': Operation not permitted
[exit 1]
--- other-socket
FAILED errno 1 Operation not permitted
--- commit
horch: git --literal-pathspecs add -- c.txt failed: fatal: Unable to create
'<p>/.git/worktrees/T3-feat/index.lock': Operation not permitted
[exit 1]
--- git-commit
fatal: Unable to create '<p>/.git/worktrees/T3-feat/index.lock':
Operation not permitted
[exit 128]
--- finish
1  check             failed          error
2  land              pending
3  cleanup           pending
[exit 1]
```

This is the fifth run. Run 1 stopped before an agent started (the script
inserted no session row). In run 2 Claude could not read a script outside the
project, and in run 3 it could not read the binary and the test client. These
were faults of the script, which is corrected. Run 4 gave the same result as
run 5 for each step that both have; it had no worktree made outside, so its agy
commit and finish failed because there was no worktree. Runs 2 to 4 were paid
too.
