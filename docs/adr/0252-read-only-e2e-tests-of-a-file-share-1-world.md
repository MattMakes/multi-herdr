# Read-only e2e tests of a file share 1 world that ends with its last user

Tests of 1 file that only read can share 1 `Harness` root and 1 server, so that
an expensive world is built once (`shared_board` in
`crates/horch-e2e/tests/run_board_api.rs`). This is the exception to the rule
of [ADR 0135](0135-the-e2e-harness-seals-each-test-with-linked-fakes.md) that
each test has its own root.

Rust never drops a `static`, so a world in a `static` skips the teardown of
[ADR 0130](0130-e2e-teardown-ends-every-process-the-harness-started.md). The
`static` holds a `Weak`, and each test holds an `Arc`. The last user drops the
server and then the `Harness`, so a leaked process still fails a test by name.

## Considered options

- `libc::atexit`: rejected. A leak aborts the process and names no test.
- A count of the users: rejected. A filtered run never reaches the count, and
  the server leaks.

## Consequences

- A test that spawns, focuses, deletes or writes builds its own world. The
  shared type gives a test the server and no `Harness`.
- With few test threads, every user can end before the next one starts. The
  world is then built again, in a new root.
- A seed that panics leaves no world. The next user builds its own.
