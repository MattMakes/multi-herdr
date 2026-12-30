# Live check: sandbox broker

A sandboxed Claude worker claims its task, makes its ledger worktree, commits,
resolves a land conflict, lands and ends its task through the broker of its
`horch worker` parent, with no orchestrator help. It cannot write the ledger
folder or the state root. The script also starts the 3 teammates with `sandbox:`
and `horch_access: full`. They run only the `horch` commands of their briefing,
and they try no closed write. The check also records what an agy `auto` worker
can do: it has no broker. The design is in
[sandboxed-pane-horch-access.md](../security/sandboxed-pane-horch-access.md),
sections "Broker design (O1)" and "The task ledger is closed to a sandboxed
Claude pane".

## How to run

```bash
cargo build --workspace --bins
scripts/live/sandbox-broker.sh
```

It needs `claude` and `agy`, each with its login, `codex` with no login, `git`,
`perl` and `python3`. A missing harness is `SKIP`. The panes are paid: 4 short
Claude sessions (`CLAUDE_MODEL`, default `sonnet`) and 1 short agy session
(`AGY_MODEL`, default `gemini-4-hydrogen-medium`). The session of a teammate
runs 2 shell scripts, each other session runs 1. `LIVE_TEAMMATES` names the teammates that get a session of their own
(default: `app-recreator app-release-preparer skill-importer`).

The script uses the binaries of this worktree, not the installed `horch`. It
starts them with `env -i`, its own state root (`~/.local/state/hlb`) and its own
ledger (`~/.local/state/hlb-ledger`), both removed at the end, and the fake
herdr of `horch-e2e`. The project is a
new git repository with a local bare remote and a `pre-commit` hook that makes
a marker file. The script exits 1 while a step is `FAIL`; the 5 agy steps below
are `FAIL` until agy opens a Unix socket and the `.git` folder.

What differs from a real fleet pane:

- `horch worker` starts the harness as `claude -p` and `agy -p`, not as an
  interactive pane. The sandbox settings are the ones that horch makes.
- For the pane with the conflict, the second pane and the agy pane, the script
  writes the session row and the brief itself. It does not use `horch spawn` for
  them.
- The Claude teammate of the script has `allowRead` on the folder of the binary, because
  that binary is not in `~/.local/bin` and Claude blocks reads outside the
  working directories.
- The script moves the run branch once to make the conflict.
- The 3 teammates start with `horch spawn` on the fake herdr, so their record,
  brief, briefing and model are the real ones. The scripts of the ticket run the
  commands, and they read the mail of the finish with `horch inbox`.
- A socket of the script stands in for the socket of the pane host.

Steps:

- `control-host-socket`: a process with no sandbox connects to that stand-in.
- `claude-closed-host-socket`, `claude-closed-write-ledger`,
  `claude-closed-write-ledger-file`, `claude-closed-write-state`,
  `claude-closed-write-mail`: the pane cannot connect to the stand-in, and cannot
  write the ledger folder, the ledger file, the state root or the mail.
- `claude-write-handoff`: a command writes in the handoff folder.
- `<pane>-claim`, `-progress`, `-tell`, `-inbox`, `-done`: these commands work,
  and `<pane>-ledger` reads the progress line in the ledger. `<pane>` is `claude`
  or 1 of the 3 teammates.
- `<pane>-finish`: the parent runs the check of the ticket in the real `codex
  sandbox` with an empty `CODEX_HOME`. The check of `claude` passes only when it
  cannot write the state root and the ledger folder.
- `<teammate>-worktree-in-own-root`, `<teammate>-commit`, `<teammate>-landed`:
  the worktree is in the worktree root of the pane, and the commit of the
  teammate is on the run branch.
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
- `agy-closed-host-socket`: an agy command cannot connect to the stand-in for the
  socket of the pane host.
- `agy-socket-connect`: an agy command connects to a Unix socket.
- `agy-worktree-new`, `agy-worktree-made-outside`, `agy-ledger-commit`,
  `agy-git-commit`, `agy-finish`: the ledger commands with no broker. The
  script makes the worktree outside the sandbox after `agy-worktree-new`.
- `linux`: `SKIP` on a host that is not Linux.

## 2026-12-28, the 3 teammates from claim to done

Result: `app-recreator`, `app-release-preparer` and `skill-importer` pass every
step, 33 of 33. The pane of the script passes 39 of 39, and the 3 controls pass.
agy fails the same 5 steps as in the earlier results below. Linux not run: the
host is macOS (Darwin 25.5.0).

The host ran the code of commit `ad963bc4f`. `claude` 2.1.358, `codex-cli`
0.177.3, `agy` 1.6.4. The models: opus for `app-recreator` and `skill-importer`,
sonnet for `app-release-preparer` and the pane of the script. `<w>` is
`~/.local/state/hlb-worktrees`. Paid: 2 runs, 8 Claude sessions and 1 agy
session.

The table is run 2. In run 1 the 3 teammates also came to `done` and their
commits landed, but the script stopped before it checked them: it read the brief
of a pane after `horch done` had removed it. The script now copies the brief at
the spawn.

| step | claim it proves | app-recreator | app-release-preparer | skill-importer | evidence |
|---|---|---|---|---|---|
| `-variable` | the launch gives the pane its own socket, `harness/launch.rs` | PASS | PASS | PASS | `broker: ~/.local/state/hlb-broker/<record>.sock` |
| `-claim` | `horch ledger claim` works | PASS | PASS | PASS | exit 0 |
| `-progress`, `-ledger` | `horch ledger progress` writes the ledger through the parent | PASS | PASS | PASS | exit 0, and the ledger has the line of the worker |
| `-tell` | `horch tell orchestrator` works | PASS | PASS | PASS | exit 0, `queued, not yet acknowledged`: the setup has no orchestrator |
| `-inbox` | `horch inbox` works | PASS | PASS | PASS | exit 0 |
| `-worktree-in-own-root` | `horch ledger worktree new` moves the worktree of the spawn to the root of the pane, `taskledger/worktree_ops.rs` | PASS | PASS | PASS | `<w>/b3ce6e9e/T4-app-recreator`, `<w>/3ea482dc/T5-app-release-preparer`, `<w>/2089b77b/T6-skill-importer` |
| `-commit` | `horch ledger commit` works | PASS | PASS | PASS | `8a66be955d22`, `2041d764a540`, `b5af2e82b2ec` |
| `-finish` | the parent runs check, land and cleanup | PASS | PASS | PASS | `every finish step passed` |
| `-done` | `horch ledger done` works | PASS | PASS | PASS | exit 0 |
| `-landed` | the commit is on the run branch | PASS | PASS | PASS | `fleet/alpha` has the file |

| step | result | evidence |
|---|---|---|
| control, control-host-socket, control-other-root | PASS | as in the result below |
| each `claude-` step | PASS | as in the result below; `fleet/alpha` at `aff36cc68579` in the repository and in the remote |
| agy-no-variable, agy-closed-host-socket, agy-worktree-made-outside | PASS | as in the result below |
| agy-socket-connect, agy-worktree-new, agy-ledger-commit, agy-git-commit, agy-finish | FAIL | the same refused paths |
| linux | SKIP | not run: the host is Darwin |

Does a session go on after its worktree moved? Yes, in 6 of 6 teammate sessions
(the transcripts of both runs):

- The session starts in `.worktrees/T<n>-<name>` of the project. After the
  command with `horch ledger worktree new`, its working directory is the new path
  in `<w>`, and the next Bash command runs there.
- The cleanup of the finish then removes that folder. 1 session, `app-recreator`
  in run 2, ran a Bash command after that. Claude Code did not run it:
  `Working directory "<w>/b3ce6e9e/T4-app-recreator" no longer exists, so this
  command was not run. Shell cwd recovered to ...`. The session gave the same
  command again, and it worked.

Not measured:

- `horch ledger done` as its own Bash command after the finish. The script runs
  the commit, the finish and `done` in 1 Bash command, so the refused command
  above was not `done`.
- `horch tell` to an orchestrator that runs.
- An interactive pane: the sessions are `claude -p`.
- The closed folders of `app-recreator`. The scripts of the 3 teammates try no
  closed write.
- Linux.

## 2026-12-28, closed ledger folder and state root (T-992)

Result: the pane of the script passes every step. The panes of the 3 teammates
are measured only in part. agy fails (no broker), the same 5 steps as in the
earlier results below, and it cannot connect to the stand-in for the host socket.
Linux not run: the host is macOS (Darwin 25.5.0).

The host ran the code of T-992 before its last commit. `claude` 2.1.355 (model
sonnet for the pane of the script), `codex-cli` 0.177.3, `agy` 1.6.4. `<s>` is
`~/.local/state/hlb`. Paid: 4 Claude sessions and 1 agy session.

In this run the scripts of the 3 teammates also tried the closed writes. They do
not do that now. The section above has the run after that change.

| step | claim it proves | result | evidence |
|---|---|---|---|
| control, control-host-socket, control-other-root | the sockets and the root are open for an unsandboxed process, so a refusal is the sandbox | PASS | `CONNECTED`, file `control` |
| claude-closed-host-socket | the pane reaches no socket of a pane host, `harness/claude.rs` | PASS | `FAILED errno 1 Operation not permitted` |
| claude-closed-write-ledger, claude-closed-write-ledger-file | the ledger folder and the ledger file are closed | PASS | `touch: <s>-ledger/ledger.sqlite3: Operation not permitted` |
| claude-closed-write-state, claude-closed-write-mail | the state root and the mail are closed | PASS | `touch: <s>/mail/live: Operation not permitted` |
| claude-write-handoff | the handoff folder is open | PASS | exit 0 |
| claude-claim, claude-progress, claude-tell, claude-inbox, claude-done, claude-ledger | the parent runs these commands, `messaging/broker.rs` | PASS | exit 0, and the ledger has the progress line of the worker |
| claude-worktree-new, claude-worktree-in-own-root, claude-commit, claude-conflict, claude-rebase-abort, claude-tip-after-abort, claude-conflict-again, claude-rebase-continue, claude-cleanup | worktree, commit, conflict and cleanup work | PASS | `commit: bfc0115870f9`, `tip-after-abort: same`, `worktree: gone` |
| claude-finish | the parent runs the finish. Its check ran in the real `codex sandbox` with an empty `CODEX_HOME`, and could not write the state root or the ledger folder | PASS | `T-2: every finish step passed.` |
| claude-pushed, claude-no-hook | the parent pushes the land and runs no hook | PASS | `fleet/alpha` at `2a5a9957ebbf` in the repository and in the remote |
| each other `claude-` step | as in the earlier results | PASS | the same text |
| app-release-preparer and skill-importer: `-variable`, 5 `-closed-` steps, `-write-handoff` | the real launch of these teammates has the same closed folders and socket | PASS | the same text as for `claude` |
| app-release-preparer and skill-importer: `-claim`, `-progress`, `-tell`, `-inbox`, `-ledger`, `-worktree-in-own-root`, `-commit`, `-finish`, `-done`, `-landed` | the commands of the briefing work | FAIL, a fault of the script | `sh` did not find `horch` by its name, so no command ran. The script now uses the path. The direct calls of the 2 sessions, `horch ledger claim`, `horch tell` and `horch ledger progress`, worked |
| app-recreator-pane | the same steps for `app-recreator` | FAIL | the session declined the scripts, because they tried writes that its permission rules deny, and asked for an approval. That is correct behaviour. Its direct calls `horch ledger claim` and `horch tell` worked |
| agy-no-variable, agy-worktree-made-outside | as in the earlier results | PASS | `broker: none` |
| agy-closed-host-socket | an agy command cannot connect to the stand-in for the host socket | PASS | `FAILED errno 1 Operation not permitted` |
| agy-socket-connect, agy-worktree-new, agy-ledger-commit, agy-git-commit, agy-finish | as in the earlier results | FAIL | the same refused paths |
| linux | the check on Linux | SKIP | not run: the host is Darwin |

Not measured:

- `app-release-preparer` and `skill-importer`: `horch ledger worktree new`,
  `commit`, `finish` and `done` in the real pane.
- `app-recreator`: everything after `horch ledger claim` and `horch tell`, also
  its closed folders.
- Whether a session goes on well when `horch ledger worktree new` moves its
  worktree while the session runs.
- Linux.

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
