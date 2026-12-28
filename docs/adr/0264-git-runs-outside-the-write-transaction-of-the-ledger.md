# Git runs outside the write transaction of the ledger

A command that makes, moves or drops a worktree of the ledger runs no git
command inside a write transaction. It records an intent in the row of the worktree, runs git, and then records the
result. SQLite has 1 write lock for the whole ledger, and a `git worktree add`
on a busy machine takes seconds to minutes. On 2026-12-27 1 command waited 62 s
for that lock, and each other `horch` command waited with it.

The intent is a JSON object in `worktrees.reason`, with the key `horch_intent`.
A column or a table would need a new schema version, and an older `horch` that
runs at the same time refuses a newer schema. The command also holds a lock
file for that worktree (`evidence/locks/wt-<id>.lock`) from the intent to the
result. The lock is free when its process is dead, so an intent with a free
lock belongs to a command that died, and an intent with a held lock belongs to
a command that still runs.

The next `worktree new`, `scratch` or `drop` in the run repairs a dead intent:

- `create`: remove the folder and the branch when nobody used them, and delete
  the row. A folder with a commit or a changed file stays, and its row becomes
  a normal open row. A folder that git did not finish stays as `abandoned`, and
  the next worktree of that name gets a suffix.
- `move`: record the new path when the folder is there, else keep the old path.
- `drop`: record the drop when the folder and the branch are gone. Else restore
  the missing files, never over a file that exists, and open the row again. The
  drop does not continue by itself, because its checks are old: a commit can be
  new since then.

A command that sees its own `git worktree add` fail does the repair of `create`
at once. Git can fail or hit its time limit after it made the folder, and the
next command would then find a folder without a row.

A claim needs no intent, because its git commands change nothing: it reads the
checked-out branch before the transaction and compares it inside. After the
commit it writes the start commit of a shared task to a file. A claim that
dies in between is run again by the worker, and the repeated claim writes the
file.

`horch spawn` makes the worktree of a task before the worker starts, with the
same `create` intent. When the launch fails, it writes that intent again and
undoes it: the repair of a dead `create` and the removal of an unused worktree
are the same work. A leftover branch that the spawn reused is moved back to the
commit in the intent (`leftover_branch_at`) and not deleted. A claim or a spawn
that finds an intent on the worktree of its task waits for the lock and repairs
it first, so a claim during a removal never gets the folder that goes away.

A `worktree new` that waited for a running drop of the same worktree fails and
asks for a second run, because its row is `abandoned` when it gets the lock.

The close of a run commits first, and then removes the gate folder with a
`drop` intent. The run stays closed when the removal fails or dies. The gate
row stays open then, and a second `run close` repairs the folder and removes
it, because no `worktree` command runs in a closed run.

An import, the watchdog and a claim of a run only read git, the disk or Herdr,
but the ledger decides what they must read. They run the transaction with the facts they have,
roll back or change nothing when a fact is missing, read it with no transaction
and run again. An intent has no use there.

A guard keeps this rule. 1 function opens each write transaction and counts it
for its thread, and the functions that start git, `gh`, Herdr or a walk of a
folder panic in a debug build when that count is not 0. A test scans the source
for another way to open a write transaction. A release build does not check,
because a late answer is better than a command that stops halfway.

## Consequences

- A repair never forces git. A repair that fails changes no row, prints why and
  runs again with the next command.
- The age of a lock never frees it, because a command can live for longer than
  any limit, for example when the machine sleeps. Only the death of its process
  does. The process is looked up on the host that the lock names, so after a
  change of the host name the lock of a dead command stays until somebody
  removes the file.
- `verified_head` runs again right before the removal, after the intent. The
  removal of the branch still names the commit that the checks proved.
- The guard sees only a path that a test runs, and only slow work on the thread
  that holds the transaction.
- For the time of the git command, a reader sees an open row whose folder is
  not there yet, or is at its old path.
- When `horch` dies and its git child lives on, the child can finish a folder
  after the repair. That folder has no row, and the next worktree of that name
  is refused until somebody removes the folder.
