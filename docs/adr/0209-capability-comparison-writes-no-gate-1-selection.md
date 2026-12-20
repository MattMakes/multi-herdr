# Capability comparison writes no GATE 1 selection

`recreate compare` prints the 3 groups and writes no file. Its summary names
the `only_outside` capabilities. The operator marks them at the GATE 1 of a
new task. The operator chose this rule on 2026-12-08.

The reason: no step read the selection file, and GATE 1 already takes the
whole capability list of the new task.

## Consequences

- To grow the internal app, run `acquire` on the new revision, compare the
  lists and decide GATE 1 again.
- `compare` is safe to run on any 2 lists, because it changes nothing.
