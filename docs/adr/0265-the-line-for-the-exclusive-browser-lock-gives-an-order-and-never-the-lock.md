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

## Consequences

- The name holds the whole record, so a process that is killed leaves no half
  written file. The next process in line removes the file of a dead process.
- A process that is suspended, or whose pid cannot be checked, keeps its place
  and does not try the lock. Each process behind it tries when the lock was free
  for 5 s for each process ahead. The line then goes on, 5 s later.
- An older `horch` takes the lock without a place in line. The order holds only
  between processes that run this version or a later one.
- The lock folder names the running command. When its `horch` is killed, the
  command still runs, and the next one waits until it ends. An older `horch`
  does not read that name and does not wait. `horch` writes the name some
  milliseconds after the command starts. A kill in that time still lets the next
  command start too early.
