- Workflows of your own: a graph of skills, each with its teammate, in
  `~/.local/share/horch/workflows/`. `horch workflow list`, `show`, `check` and
  `plan` work with them and take an id or a name. `list` has a new column
  `SOURCE` (`built-in` or `yours`). It leaves out a workflow with a problem
  and says how many it left out. `horch workflow check` prints the problems.
- `horch workflow search "<words>"` ranks the built-in workflows and yours.
  `horch skills search` also lists workflows, and its JSON marks the kind of
  each hit.
- An unknown workflow name prints the 3 nearest ids.
