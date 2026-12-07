# Application recreation is a second bundled skill on the intake library

Application recreation is the bundled skill `app-recreate`. It is not an
expansion of `skill-intake`. The 2 skills share 1 library, `intakelib`, which
stays inside `skill-intake` and is not copied. A skill harvest must never run
a source file, and application recreation must run the outside app to observe
it. 1 skill with both behaviors would weaken the harvest rules.

## Consequences

- `skill-intake`, its `intake` command and the persona `skill-importer` keep
  their pipeline, gates, exit codes and output. `skill-importer` cannot spawn
  `intake-observer`.
- A persona that runs `app-recreate` carries both skills, so that the
  `recreate` launcher finds `intakelib` beside it.
- `app-recreate` keeps its own state base, so that its tasks never collide
  with harvest tasks.
- A change to `intakelib` must keep the `skill-intake` tests green.
