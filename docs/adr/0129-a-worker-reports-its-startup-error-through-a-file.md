# A worker reports its startup error through a file

A worker pane line starts with `exec`, so a real pane closes when
`horch worker` exits and takes the worker's stderr with it. A worker that
dies before it registers therefore writes its startup error to a file
under the `startup-errors` folder of the horch data dir. `horch spawn`,
which waits for the worker to register, reads that file, fails with its
text and deletes it.

## Consequences

- The e2e test `crates/horch-e2e/tests/startup_error.rs` runs fake-herdr in
  the `exec` scenario, so the pane really runs `horch worker` and closes
  with it.
