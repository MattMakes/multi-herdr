# Tests run every new executable once before timing it

The unit, integration and e2e tests run each fake executable they write or
link once, untimed, before any timed call uses it. macOS scans a new
executable at its first exec (syspolicyd `GK performScan` and an XProtect
pass). The scans run 1 at a time, about 0.2 s each, so with 30 new
executables at once the last waits 5.5 s. Under load 1 scan takes 14 to
35 s. Inside a timed wait that scan turns into a spurious timeout.

The helpers are `write_warmed` for the unit and integration tests, and
`warm_built_fakes` and `Harness::write_warmed` in `crates/horch-e2e`. The
e2e harness links the built fakes into `bin/`, so it runs every built fake
once before the first test uses it.

## Consequences

- A test that writes or links an executable and then waits on it with a
  deadline gets the executable from a warm helper. A fake that a real,
  short timeout guards is warmed with a call that records nothing.
- Fake scripts take a `warm` argument that ends the script before its
  body, so a slow body costs nothing in the warm run. Product code never
  passes `warm`.
- On Linux, a test thread that forks while another thread writes a script
  can hold the script open for writing. Exec then fails with "Text file
  busy" (ETXTBSY) until that child execs, so the warm run retries that
  error.
- Where a test can avoid a new executable, it does, for example by
  running a script through an interpreter that is already on the disk.
