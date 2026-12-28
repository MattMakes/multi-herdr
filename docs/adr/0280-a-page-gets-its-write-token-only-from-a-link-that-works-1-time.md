# A page gets its write token only from a link that works 1 time

The telemetry server and the review server listen on `127.0.0.1`, and any local
process can read what they serve. So nothing that they serve may be enough to
write. `GET /` and `telemetry/server.json` hold no write token.

`horch telemetry open` and `horch review` make a link with a key after the `#`.
The page takes the key out of the address, sends it to `POST /api/unlock` and
gets the write token. The server accepts each key 1 time. The page keeps the
token in memory only, because a cookie goes to each port of the host and the
browser writes `sessionStorage` to the disk as plain text.

The review server keeps its token in its own process. The telemetry token must
reach another process, `horch telemetry open`, so it is in
`<state root>-broker/page-key/telemetry.json`. The folder is outside the state
root. The sandbox of each sandboxed Claude pane closes it to reading, and so does
each `codex sandbox` that horch starts: the check, the sweep, the land step and
the `run` hooks of a Codex worker. The file also holds the address of the server. `open` adds
a key only when that address is the one in `server.json`, because `server.json`
is in the state root.

Both servers refuse to be shown in a frame (`frame-ancestors 'none'`).

## Considered and refused

- Close the port of horch in the sandbox. The Codex sandbox has no rule for 1
  local port, and a pane needs `127.0.0.1` for its own test servers.
- Keep the token in the data root. The check of a Codex worker knows only the
  state root, and 2 state roots with 1 data root would overwrite the file.

## Consequences

- A page only reads after a reload, after a restart of the collector, and when
  it is opened in another way than by its link. It names the command that opens
  it for writing.
- The `GET` routes stay open to each local process. They change nothing.
- The key is in the arguments of the browser command for a short time. When
  another process uses it first, the page says that its link was used before.
- The profile of a Codex pane does not close the folder to reading. While a
  profile denies a read, Codex 0.177.3 keeps its sandbox on a command that an
  execpolicy rule allows. Each plain `horch` command of the briefing then runs in
  the sandbox, and the worker cannot claim, report or finish
  ([ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md)).
  The pane cannot write the folder.
- A new kind of sandboxed pane must close the folder of `page_key_dir` too.
