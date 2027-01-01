# Install a horch that changes the ledger schema, and go back

All fleets of a computer share 1 task ledger, `~/.horch/ledger.sqlite3`. A
newer installed horch upgrades that file with its first command that needs it.
An older horch refuses the file when the floor of the file is above its own
schema version. Schema 17 has floor 17 because older importers cannot read a
worktree claim linked to an orchestrator without a run. Horch of schema 15
would also ignore review loops and gate defaults. A build or copy of horch
does not upgrade the file. The installed
horch waits to upgrade while a process of a fleet would lose access. This
page gives the order of an update and the way back to horch 0.8.1.

The reasons are in [ADR 0274](adr/0274-the-ledger-can-go-1-schema-back.md) and
[ADR 0297](adr/0297-an-older-horch-keeps-its-ledger-and-a-fleet-runs-from-the-folder-of-its-build.md).

## An update that waits

`horch install` exits with 3 when it would change the schema and lock out a
worker, a finish run or a watchdog of any fleet that lives. The message names
each process and its project. The old binary, its roster and its skills stay,
and the ledger keeps its schema. The new build is only kept in
`~/.local/share/horch/versions/`.

`horch self-update` and the update at the start of `horch fleet` run the
`install` of the new release, so they wait too. `horch fleet` prints that the
release is not in use yet (horch 0.8.1 and older: `the update failed`), goes on
with the old horch and starts the fleet. The next start tries again.

A worker whose process is dead does not block the update. When no process is
left, the update installs. To update while the fleets run, use the order below.

## Install while 2 fleets run

| Step | Do | Check |
|---|---|---|
| S1 | Set `HORCH_NO_UPDATE=1` in each terminal that starts a fleet, until S9 is done | No fleet starts without it |
| S2 | In both projects, run `horch ledger auto-spawn pause`. Spawn nothing by hand | `horch ledger status`: each live worker has a task |
| S3 | Let each sandboxed Claude worker finish. Its commits go through a process of the old horch, which cannot write to the new schema | `horch ledger status` names none of them |
| S4 | Copy `~/.local/bin/horch` to `~/.local/bin/horch-0.8.1`. Write down the commit of the main checkout | `shasum -a 256` of both files is equal |
| S5 | Bring the main checkout to the new commit, then run `HORCH_ALLOW_LEDGER_MIGRATE=1 just install`. The variable allows the install while the fleets run, and the install upgrades the ledger | `shasum -a 256 ~/.local/bin/horch` differs from S4 |
| S6 | Run `horch ledger status` in 1 project | `sqlite3 ~/.horch/ledger.sqlite3 'PRAGMA user_version'` prints 17, and 1 new `ledger.v15-backup-*` file exists |
| S7 | At once, move each `~/.horch/ledger.v*-backup-*.sqlite3` to another folder. Each command of an old process checks the newest backup there while it holds the write lock | `ls ~/.horch/ledger.v*-backup-*` finds nothing |
| S8 | In each project, run `horch ledger status`, then `horch inbox` in the orchestrator pane. Then run `horch telemetry ensure` 1 time | The board names a watchdog and does not say `OLD BINARY` |
| S9 | Run `horch ledger auto-spawn resume` in both projects. Replace each old worker pane when its task is done | In the end, `horch ledger status` shows only workers that started after S5 |

In the schema 16 rehearsal, a 400 MB upgrade took 9 to 14 s and writers waited
up to 10 s. The binary and the roster of the main checkout must change together,
because the launchers read `teammates/` there.

Before S5, the way back is to put the old binary and the old commit back.

### What a worker of the old horch cannot do after the update

Its agent runs on, and each `horch` command that it types uses the new binary.

- Its supervisor cannot record a checkin or the exit of the agent. The new
  watchdog puts the task back in the queue when the agent ends without
  `horch ledger done`.
- A worker that has no task yet is stopped by the new watchdog. Its task stays
  in the queue.
- Its session record has no digest of the brief. So its `horch spawn` is
  refused, and the worker asks the orchestrator. Its `horch done` reports to
  the orchestrator, also when another worker spawned it.
- A sandboxed Claude worker cannot commit until its pane is replaced. Its files
  stay in the worktree.
- A sandboxed Claude pane that the old horch started keeps the old sandbox
  grants until it ends. A new pane writes the ledger only through its parent
  ([ADR 0275](adr/0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md)).

## Go back from schema 17

`horch ledger step-back` sets the ledger from schema 17 to 15, the schema
that horch 0.8.1 uses. No release used schema 16. Every record stays, including
orchestrators without a run. Step-back reports how many of their record links
it saves. Horch 0.8.1 imports their worktree claims without those links. The
file has no compatibility floor after the step back, so the next upgrade
checks for live processes again. That upgrade restores the saved record links
and fills in project roots for workers added by horch 0.8.1.

The command looks for the installed horch in `PATH` and in `~/.local/bin`. It
refuses when it finds none, when 1 of them is the new horch, or when the 2 are
different files. The message names the paths. When horch is installed in another
folder, put that folder on `PATH` for B2 to B5.

| Step | Do | Check |
|---|---|---|
| B1 | In both projects, run `horch ledger auto-spawn pause` | `horch ledger auto-spawn status` says paused |
| B2 | Copy `~/.local/bin/horch` to `~/.local/bin/horch-new`, and run `~/.local/bin/horch-new ledger step-back` from a terminal outside every fleet | It refuses, because the new horch is still installed, and it names the path. It prints the tasks of the section below |
| B3 | Put the old binary back with a rename: `cp ~/.local/bin/horch-0.8.1 ~/.local/bin/horch.tmp && mv ~/.local/bin/horch.tmp ~/.local/bin/horch`. Put the main checkout back to the old commit | `shasum -a 256` of the 2 old files is equal |
| B4 | Run `~/.local/bin/horch-new ledger step-back` again | It prints each worker, finish run, watchdog and telemetry collector of the new horch that still runs, with the command that stops it |
| B5 | Run these commands in the printed order, then run B4 again until it says that the ledger went to schema version 15. A stopped worker puts its task back in the queue | `sqlite3 ~/.horch/ledger.sqlite3 'PRAGMA user_version'` prints 15, and again after 1 minute |
| B6 | With the old horch, run the command that B2 printed for each open gate and each review loop | `horch ledger status` shows the holds |
| B7 | Run `horch ledger auto-spawn resume` in both projects | The board names a watchdog |

Workers that the old horch started before the update stay. They write to the
ledger again after B5.

### Tasks with a gate or a review loop

- A gate with a default answer loses the default and its time. The old horch
  shows it as a normal gate, and nothing starts by itself. For yes, run
  `horch ledger requeue`. For no, run `horch ledger cancel`.
- WARNING: the old horch ignores a review loop. After `Verdict: changes` it adds
  no fix task, and it starts the tasks that wait for the review. Hold those
  tasks before the review ends. The command prints a `horch ledger hold` line
  for each of them.

### When a process upgrades the ledger again

After the step back, a process of the new horch that started before it cannot
upgrade the ledger. It fails with a message that says to stop it. This holds
also for a mail courier, which `step-back` cannot name because it records no
PID. A new horch that starts after the step back upgrades the ledger as usual, when
no process of the old horch lives. So a second update needs only the order of
the install.

horch compares the start time of its own process with the time of the step
back. This is the only place that uses the clock:

- When the clock was set back after the step back, a new horch is refused until
  the clock passes that time. The message says so. Correct the clock, or set
  `HORCH_ALLOW_LEDGER_MIGRATE=1`.
- When the clock was set back between the start of a courier and the step back,
  that courier can upgrade the ledger again. No record is lost, and the next
  command of the old horch fails and names schema 17. Stop the courier and run
  the step back again.

Which workers and watchdogs belong to the new horch does not depend on the
clock. The upgrade records the PID and the start time of each process that
lived at that moment. A PID that another program uses now has another start
time, so it counts as ended.

## Restore the automatic backup

Use the backup only when the ledger is damaged. Each record that was written
after the backup is lost. A horch that refuses a newer ledger prints steps 2
and 3 as 1 shell command.

1. Stop every fleet and every horch process.
2. Move `ledger.sqlite3`, `ledger.sqlite3-wal` and `ledger.sqlite3-shm` to
   another folder. SQLite reports a malformed file when an old `-wal` file is
   next to the restored ledger.
3. Copy the backup to `ledger.sqlite3`. Never copy it over the old file: a
   process that still has the old file open writes its old log into it.
4. Put the old binary and the old commit back.
5. Check that `sqlite3 ~/.horch/ledger.sqlite3 'PRAGMA quick_check'` prints
   `ok`.
