- No file holds the write token of the telemetry page. `horch telemetry open` gets
  its key from the collector through a private Unix socket, which a sandboxed
  Claude worker and a Codex worker cannot open.
- On Windows the telemetry page only reads, because it has no such socket. Set or
  clear an override with `horch quota set` and `horch quota clear`.
