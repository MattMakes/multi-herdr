- `horch workflow fork <id> --name <name>` copies a workflow. A copy of a
  built-in workflow keeps its gates, checks, reviews, loops and hooks.
- `horch workflow export` writes the file of a workflow, `horch workflow save`
  replaces a workflow with your changed file, and `horch workflow import` shows,
  checks and adds a file of another person. A file cannot bring a command, a
  check or a hook.
- `horch workflow show --json` prints the revision, the problems, the hints and
  the graph with the rule and the gate of each phase.
