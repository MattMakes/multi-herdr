- `horch` commands that read the sessions of a project, such as `horch inbox`,
  `horch sessions`, `horch context` and `horch spawn`, no longer slow down with
  the square of its history. With 20,000 workers and 20,000 sessions, a read
  took more than 20 s of CPU. It now takes less than 1 s.
