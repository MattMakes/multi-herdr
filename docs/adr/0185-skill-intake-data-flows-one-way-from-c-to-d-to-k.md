# skill-intake data flows one way from C to D to K

skill-intake roles pass data in 1 direction, C to D to K, and the sandbox
of each role writes only its own side. Where a file sits follows from who
may write it, not from who reads it.

## Consequences

- The status file of the analyst is in D although its brief is in C,
  because the analyst's sandbox writes only D
  (`skills/skill-intake/scripts/intakelib/roles.py`).
- When a lost fleet worker is spawned again, the domain snapshot of the
  first attempt stays and is passed to the new attempt, because the result
  check compares the writes of both workers against it.
- Every verify run rewrites `K/fixes.json`, pass or fail, so a stale fix
  list never outlives the verify that made it.
