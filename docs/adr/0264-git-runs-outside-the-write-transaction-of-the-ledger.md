# Git runs outside the write transaction of the ledger

`horch ledger worktree` runs no git command inside a write transaction. It
records an intent in the row of the worktree, runs git, and then records the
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

A claim needs no intent, because its git commands change nothing: it reads the
checked-out branch before the transaction and compares it inside. After the
commit it writes the start commit of a shared task to a file. A claim that
dies in between is run again by the worker, and the repeated claim writes the
file.

## Consequences

- A repair never forces git. A repair that fails changes no row, prints why and
  runs again with the next command.
- `verified_head` runs again right before the removal, after the intent. The
  removal of the branch still names the commit that the checks proved.
- For the time of the git command, a reader sees an open row whose folder is
  not there yet, or is at its old path.
- When `horch` dies and its git child lives on, the child can finish a folder
  after the repair. That folder has no row, and the next worktree of that name
  is refused until somebody removes the folder.
