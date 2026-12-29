# A page gets its write token only from a link that works 1 time

The telemetry server and the review server listen on `127.0.0.1`, and any local
process can read what they serve. So nothing that they serve may be enough to
write. `horch telemetry open` and `horch review` make a link with a key after
the `#`. The page sends the key to the server and gets the write token. The
server accepts each key 1 time.

No file holds a token or a key. The server keeps its token in its own process,
and the page keeps it in memory only: a cookie goes to each port of the host,
and the browser writes `sessionStorage` to the disk as plain text.
`horch telemetry open` is another process, so it asks the collector for a link
on a private Unix socket in `<state root>-broker`. No sandboxed pane can reach
that folder.

Rejected:

- A token in a private file that the sandbox closes to reading. While a profile
  denies a read, Codex 0.177.3 keeps its sandbox on a command that an execpolicy
  rule allows. Each plain `horch` command of the briefing then runs in the
  sandbox, and the worker cannot claim, report or finish.
- A sandbox that closes the port of horch. Codex has no rule for 1 local port,
  and a pane needs `127.0.0.1` for its own test servers.
- The private file on Windows only. A sandboxed process there could read it.

## Consequences

- A page only reads after a reload, after a restart of the collector, and when
  it is opened without its link. It names the command that opens it for writing.
- The `GET` routes stay open to each local process. They change nothing. Both
  servers refuse to be shown in a frame.
- The key is in the arguments of the browser command for a short time. When
  another process uses it first, the page says that its link was used before.
- On Windows the page only reads, because the stable Rust standard library has
  no Unix socket there. It also only reads when the path of the socket is too
  long, and the collector then prints a warning.
- A process of the operator that is in no sandbox can ask for a key. It can also
  write the files of the state root directly.
- A new kind of sandboxed pane must not open the Unix sockets of
  `<state root>-broker`, except its own.
