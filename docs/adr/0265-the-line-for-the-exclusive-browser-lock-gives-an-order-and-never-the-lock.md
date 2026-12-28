# The line for the exclusive browser lock gives an order and never the lock

`horch browser run-exclusive` lets the command that came first run first. Each
waiting process writes 1 empty file in `browser/exclusive.queue/`, with its
number, its pid and its start time in the name. A process tries
`exclusive.lock` only when no live process has a smaller number. On 2026-12-27
6 processes waited 5 to 13 minutes, because each one tried the lock every 20 ms
with no order.

`exclusive.lock` stays the only thing that lets a command run. An older `horch`
does not know the line, and an old and a new one run on the same machine. So a
wrong order can cost time, and it can never let 2 commands run together.

An order does not help when the first command hangs. On 2026-12-27 a test run
at 0% CPU held the lock for 30 minutes while 4 commands waited. So a command has
a limit of 900 s, and `--limit <seconds>` changes it. `horch` ends only the
process group that it started. `--hold` starts nothing, and its caller can record
for 20 minutes, so it has no limit by default.

## Consequences

- The name holds the whole record, so a process that is killed leaves no half
  written file. The next process in line removes the file of a dead process.
- A process that is suspended, or whose pid cannot be checked, keeps its place
  and does not try the lock. Each process behind it tries when the lock was free
  for 5 s for each process ahead. The line then goes on, 5 s later.
- A waiting process sees the lock only when it runs, and a busy machine can stop
  it for seconds. So its count of free time starts again when the number of
  processes ahead changes: that change shows that the lock was taken between 2
  of its looks.
- A process that the machine does not run for 5 s is the same as a suspended
  one. The order holds between processes that run.
- An older `horch` takes the lock without a place in line. The order holds only
  between processes that run this version or a later one.
- The lock folder names the running command. When its `horch` is killed, the
  command still runs, and the next one waits until it ends. An older `horch`
  does not read that name and does not wait. `horch` writes the name some
  milliseconds after the command starts. A kill in that time still lets the next
  command start too early.
- At the limit, `horch` first prints which command it ends and how to give it
  more time. It then sends SIGTERM to the group, and SIGKILL to what is left
  after 5 s. It exits 124. A command that exits 124 itself gives the same code,
  and only the line on stderr tells them apart.
- A command whose stdin is a terminal gets no group of its own. At the limit,
  `horch` then ends only the command, and its children can live on. A child that
  left the group also lives on.
- `--hold --limit` releases the lock at the limit and ends no process. The
  browser of its caller can then run together with the next one.
- The limit is in the `horch` process that started the command. When that `horch`
  is killed, its command has no limit.
- The lock folder has a record of its holder: the worker, the command and the
  time. A waiting process prints it at the start and then each minute. The value
  of each `NAME=value` in the command is cut before the record is written, so no
  environment is stored or printed. The value of an option with a name such as
  `--token`, `--api-key` or `--password` is cut too, after `=` and after a space.
  A secret in any other argument is still shown. An older `horch` writes no record, and the
  line then has only the pid.
