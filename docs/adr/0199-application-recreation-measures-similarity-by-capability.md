# Application recreation measures similarity by capability, not exact output

An internal app matches an outside app when it provides each selected
capability and the behavior test of that capability passes. Output format,
internal names, layout and wording can differ. Equality of exact output,
layout or pixels is not a goal and not a test. A clean-room writer never
sees the outside source, and an exact match would push the writer to copy
the expression of the outside app.

## Consequences

- Each capability carries behavior rules and acceptance criteria that do
  not depend on exact layout or names. GATE 2, the check that a unit passes
  before export, runs those tests.
- A difference that no capability rule names is not a failure. A behavior
  that matters must be written as a rule.
- The capability comparison (`recreate compare`) matches capabilities and
  their behavior rules. It does not compare output.
- `recreate compare` prints its 3 groups and writes no file, so it is safe
  to run on any 2 lists. The operator chose this on 2026-12-08: no step
  read a selection file, and GATE 1 already takes the whole capability
  list of a new task. To grow the internal app, the operator runs
  `acquire` on the new revision, compares the lists and decides GATE 1
  again.
