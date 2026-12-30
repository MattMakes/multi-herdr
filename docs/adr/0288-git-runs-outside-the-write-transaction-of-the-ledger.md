# Git runs outside the write transaction of the ledger

SQLite has 1 write lock for the whole ledger, and a `git worktree add` on a busy
machine takes seconds to minutes. On 2026-12-27 1 command waited 62 s for that
lock, and each other `horch` command waited with it. So a command that makes,
moves or drops a worktree records an intent in the row of the worktree, runs
git, and then records the result. It holds a lock file for that worktree from
the intent to the result. An intent with a free lock belongs to a command that
died, and the next worktree command, claim or spawn repairs it.

The intent is JSON in `worktrees.reason`. A column or a table would need a new
schema version, and an older `horch` that runs at the same time refuses a newer
schema.

A guard keeps the rule: in a debug build, the functions that start git, `gh`,
Herdr or a walk of a folder panic inside a write transaction. A release build
does not check, because a late answer is better than a command that stops
halfway.

## Consequences

- A repair never forces git and never removes work. A folder with a commit or a
  changed file stays and gets a normal open row. A repair that fails changes no
  row and runs again with the next command.
- A dead `drop` does not continue by itself: its checks are old, and a commit
  can be new since then. `verified_head` runs again directly before a removal.
- A command that sees its own `git worktree add` fail repairs it at once. Git
  can fail after it made the folder, and the next command would then find a
  folder without a row.
- `horch spawn` makes the worktree of a task before the worker starts, and
  undoes it when the launch fails. A leftover branch that the spawn reused is
  moved back and not deleted.
- A claim, an import and the watchdog need no intent, because their git commands
  change nothing. They read before the transaction and compare inside it, or run
  again when a fact is missing.
- The close of a run commits first and then removes the gate folder. The run
  stays closed when the removal fails, and a second `run close` repairs it.
- The age of a lock never frees it, because a command can live for longer than
  any limit, for example when the machine sleeps. Only the death of its process
  does. After a change of the host name, the lock of a dead command stays until
  somebody removes the file.
- The guard sees only a path that a test runs, and only slow work on the thread
  that holds the transaction.
- For the time of the git command, a reader sees an open row whose folder is not
  there yet, or is at its old path.
- When `horch` dies and its git child lives on, the child can finish a folder
  after the repair. That folder has no row, and the next worktree of that name
  is refused until somebody removes the folder.
