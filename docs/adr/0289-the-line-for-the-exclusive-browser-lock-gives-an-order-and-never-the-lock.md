# The line for the exclusive browser lock gives an order and never the lock

`horch browser run-exclusive` lets the command that came first run first. Each
waiting process has 1 empty file in a queue folder, and it tries the lock only
when no live process is ahead of it. On 2026-12-27 6 processes waited 5 to 13
minutes, because each one tried the lock every 20 ms with no order.

The lock file stays the only thing that lets a command run. An older `horch`
does not know the line, and an old and a new one run on the same machine. So a
wrong order can cost time, and it can never let 2 commands run together.

An order does not help when the first command hangs: a test run at 0% CPU held
the lock for 30 minutes while 4 commands waited. So a command has a time limit,
which `--limit` changes. `--hold` starts nothing, and its caller can record for
a long time, so it has no limit by default.

## Consequences

- The name of the queue file holds the whole record, so a process that is killed
  leaves no half written file.
- A process that is suspended keeps its place and does not try the lock. The
  processes behind it go on when the lock was free for some seconds. So the
  order holds only between processes that run, and only between processes of a
  `horch` that knows the line.
- When the `horch` of a running command is killed, the next one waits until the
  command ends. An older `horch` does not wait. The killed `horch` also takes
  the time limit with it.
- At the limit, `horch` ends only the process group that it started, says how to
  give more time, and exits 124. A command on a terminal has no group of its
  own, so its children can live on.
- `--hold --limit` releases the lock and ends no process, so the browser of its
  caller can then run together with the next one.
- The lock names its holder, and a waiting process prints it. The values of
  environment assignments and of options with a name such as `--token` are cut
  first. A secret in any other argument is still shown.
