# Identifiers are typed values with fixed formats

`crates/horch-core/src/ids.rs` defines each identifier as its own type with
a fixed format. New ids are UUIDv7: they start with the Unix millisecond
timestamp, so ids sort by time. horch mints them by hand from v4
randomness, so the enabled feature set of the `uuid` crate stays as it is.

## Consequences

- The head of a UUIDv7 is its timestamp, so ids that were made close
  together share it. Only the tail is random.
- `RoleName` rejects `/`, `\` and `..`. A role names a mailbox file and a
  pane, so it must stay 1 path segment and can never leave its directory.
