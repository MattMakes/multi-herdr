# Recreation gates trust only records that the judged roles cannot write

Each task of application recreation has 5 roots: the sides `C`, `D` and `K`,
the authority root `A` and the operator root `O`. A step that writes a file
which a later gate trusts also writes its SHA-256 to `A`. The gate reads the
file only through that record. Domain incidents are recorded in `A` too. The
GATE 1 decision is in `O`, and only `recreate gate1 --decision`, run by the
operator, writes it. The other operator approvals, the public names and the
toolchain folders, are also in `O`. No role sandbox opens `A` or `O`.

The reason: the roles that a gate judges can write their own side. A digest
that lies beside the file proves nothing about who wrote it.

## Consequences

- A role that changes a trusted file causes a task incident. Only the
  incident record in `A` halts the task or stops a unit. A copy in `C` is for
  the reader.
- The operator runs the GATE 1 decision in an own terminal. A fleet pane is
  refused. `gate1` writes a stop under `state.transition`. `export` holds
  `state.transition` from its second check of `O` until it publishes, so a
  stop cannot fall between that check and the delivery.
- `authority.record` writes the `A` entry with the key `previous`, then the
  file, then the entry without `previous`. A gate refuses a record that
  holds `previous`.
- The controller sandbox can write `A`. No check finds a controller that
  changes a file and its record together.
- A new file that a gate trusts needs a record from the step that makes it.
  `skills/app-recreate/references/authority.md` lists the files.
- A role sandbox opens the sides of every task, so a role can write a side
  of another task. A changed file with a record in `A` is refused. A change
  to a file with no record is found only while a role of that task runs.
- A step reads a trusted file only through `authority.check` or
  `authority.trusted`. Only the step
  that made or judged a file calls `authority.record` for it. A step never
  records a file that a role wrote after the step ran.
