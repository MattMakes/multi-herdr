- `horch browser run-exclusive -- <command>` now ends a command that holds the
  browser lock for more than 900 s, says so on stderr and exits 124. Before, 1
  command that hung could block the browser of the machine. Give a longer or a
  shorter limit with `--limit <seconds>`. `--hold` takes the same option and has
  no limit without it.
- A command that waits for the browser lock now says at once who holds it: the
  pid, the worker, the command and for how long. It repeats the line each
  minute.
