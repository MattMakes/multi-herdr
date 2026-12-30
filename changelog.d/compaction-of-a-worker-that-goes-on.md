- When a worker sends a `NOTE:` that it goes on without the compaction and it
  shows no stop before the time limit, horch reports a `NOTE:` with the words of
  the worker. Before, horch sent a `BLOCKED:` line that asked for an action.
