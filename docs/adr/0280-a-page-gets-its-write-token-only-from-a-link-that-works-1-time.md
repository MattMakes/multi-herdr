# A page gets its write token only from a link that works 1 time

The telemetry server and the review server listen on `127.0.0.1`, and any local
process can read what they serve. So nothing that they serve may be enough to
write. `GET /` and `telemetry/server.json` hold no write token.

`horch telemetry open` and `horch review` make a link with a key after the `#`.
The page takes the key out of the address, sends it to `POST /api/unlock` and
gets the write token. The server accepts each key 1 time. The page keeps the
token in memory only, because a cookie goes to each port of the host and the
browser writes `sessionStorage` to the disk as plain text.

Each server keeps its token in its own process, and no file holds a token or a
key. `horch review` makes the link in the process of its server. `horch telemetry
open` is another process, so it asks the collector on the Unix socket
`<state root>-broker/page-key.sock` (folder `0700`, socket `0600`). Each
connection gets 1 link with a new key, and never the token. `open` uses the key
only when the address in that link is the one in `server.json`.

A sandboxed pane cannot reach the socket. The folder is outside the state root
and outside each folder that a pane may write. A Codex pane, and each `codex
sandbox` that horch starts, opens only the Unix sockets below `<state root>/tmp`.
A sandboxed Claude pane opens only its own broker or report socket. No profile
needs a rule that names the key.

Both servers refuse to be shown in a frame (`frame-ancestors 'none'`).

## Considered and refused

- Keep the token in a private file that the sandbox closes to reading. While a
  profile denies a read, Codex 0.177.3 keeps its sandbox on a command that an
  execpolicy rule allows. Each plain `horch` command of the briefing then runs in
  the sandbox, and the worker cannot claim, report or finish
  ([ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md)).
- Close the port of horch in the sandbox. The Codex sandbox has no rule for 1
  local port, and a pane needs `127.0.0.1` for its own test servers.
- Keep the private file on Windows only. A sandboxed process there could read it.

## Consequences

- A page only reads after a reload, after a restart of the collector, and when
  it is opened in another way than by its link. It names the command that opens
  it for writing.
- The `GET` routes stay open to each local process. They change nothing.
- The key is in the arguments of the browser command for a short time. When
  another process uses it first, the page says that its link was used before.
- On Windows the page only reads, because the stable Rust standard library has no
  Unix socket there. `horch quota set` and `horch quota clear` still change an
  override. The refresh button and the Jump button of the page do not work.
- The page also only reads when the path of the socket is over 103 bytes. The
  collector then prints a warning that names the limit.
- A process of the operator that is in no sandbox can ask for a key. It can also
  write the files of the state root directly.
- A new kind of sandboxed pane must not open the Unix sockets of
  `<state root>-broker`, except its own.
