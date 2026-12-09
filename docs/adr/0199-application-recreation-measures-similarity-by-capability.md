# Application recreation measures similarity by capability, not exact output

An internal app matches an outside app when it provides each selected
capability and the behavior test of that capability passes. Output format,
internal names, layout and wording can differ. Equality of exact output,
layout or pixels is not a goal and not a test. A clean-room writer never
sees the outside source, and an exact match would push the writer to copy
the expression of the outside app. The spec is `docs/specs/recreate.md`.

## Consequences

- Each capability carries behavior rules and acceptance criteria that do
  not depend on exact layout or names. GATE 2, the check that a unit passes
  before export, runs those tests.
- The capability comparison matches capabilities and their behavior rules.
  It does not compare output.
- A difference that no capability rule names is not a failure. A behavior
  that matters must be written as a rule.
