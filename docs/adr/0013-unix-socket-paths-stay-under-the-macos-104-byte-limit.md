# Unix socket paths stay under the macOS 104-byte limit

A Unix socket path holds at most 104 bytes on macOS (`sun_path`), the last
one a NUL. horch keeps every socket path it makes inside that limit and
refuses a longer one by name rather than cutting it. horch puts its relay,
report and Prime daemon sockets under its state dir, so a long state root
breaks the bind, and the refusal tells the operator to set a shorter
`HORCH_STATE_DIR`.

## Consequences

- The limit is `prime::MAX_SOCKET_BYTES`
  (`crates/horch-core/src/harness/prime.rs`). A path is checked before
  anything is created.
- The folder of a Prime daemon launch has a short hex name and no role
  slug, so its socket path stays short.
- The default macOS temp folder is long. A test that binds a socket puts
  its folder under `/tmp` with a short prefix, and the e2e harness root is
  a short path under `/tmp` for the same reason.
