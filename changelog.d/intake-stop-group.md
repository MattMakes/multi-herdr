- `recreate acquire` no longer stops with `Operation not permitted` on macOS when
  a git transfer over the size cap ends at the moment that it is stopped. It
  gives the size refusal.
