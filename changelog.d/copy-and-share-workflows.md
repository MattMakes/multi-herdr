- `horch workflow fork <id> --name <name>` copies a workflow. A copy of a
  built-in workflow keeps its gates, checks, reviews, loops and hooks.
- `horch workflow export` writes the file of a workflow, `horch workflow save`
  replaces a workflow with your changed file, and `horch workflow import` shows,
  checks and adds a file of another person. A file cannot bring a command, a
  check or a hook.
- `horch workflow show --json` prints the revision, the problems, the hints and
  the graph with the rule and the gate of each phase. `horch workflow show` of a
  copy names its original and prints the guide of it.
- When a changed link lets a phase start before an approval or a review, horch
  names both at the save, at the import and in `show`.
- A copy of a workflow that never ran for real says "not proven by a live test"
  in `list`, `search` and `show`.
- `horch workflow list --json` also has your drafts, and each row has a `state`.
