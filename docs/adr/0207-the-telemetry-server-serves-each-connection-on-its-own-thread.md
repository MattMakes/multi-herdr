# The telemetry server serves each connection on its own thread

The telemetry web server accepts connections on a `std::net::TcpListener` and
gives each connection its own thread. `server/http.rs` reads HTTP/1.1
requests with a `Content-Length` body and writes each reply with a
`Content-Length` header.

`tiny_http` 0.12 served the page before. Its thread pool can queue a new
connection behind a thread that serves a keep-alive connection, because a
woken thread still counts as idle. That keep-alive connection ends only when
the browser closes it, and `tiny_http` drops a `Connection` header from a
response, so horch could not end it. One page module then arrived about 59 s
late, and the page stayed blank. A fork or a `[patch]` of `tiny_http` was
refused, so horch has its own small server.

## Consequences

- **At most 64 connections are open.** A connection over the limit gets 503.
  The acceptor thread writes it and does not wait for the client.
- **A request head and body must arrive within 30 s.** The time counts from
  the connect or from the previous reply, so an idle connection and a client
  that sends 1 byte each second both close. Its thread ends with it. A write
  that blocks for 30 s also closes the connection.
- **The parser is strict.** A head over 16 KiB, more than 100 headers, a line
  without CRLF, a control byte other than tab, a header name that is not a
  token, or 2 different `Content-Length` values get 400.
- **A request with `Transfer-Encoding` gets 400.** The page sends bodies with
  `Content-Length` only.
- **A reply that leaves a body unread closes the connection.** The server
  reads and drops at most 1 MiB of that body first, so the client gets the
  reply and not a reset.
- **A stop does not wait for a server thread.** On SIGTERM, SIGINT or
  SIGHUP, the main thread wakes the acceptor thread with 1 connection,
  removes `server.json` and returns. It joins no acceptor, connection or
  event stream thread. A second signal can interrupt a plain `connect`, and
  the wake-up is then lost on macOS, so a join could wait for ever. The
  wake-up uses `connect_timeout`, which a signal does not interrupt. The
  process exit closes their sockets, so a keep-alive client and an event
  stream client read the end of the stream. A request that is in a handler at
  that moment gets no reply. The quota override POST replaces its file by a
  rename, so a stop leaves the old file or the new one, never a part.
- **The skill graph loads on its own thread.** Its load can take seconds, and
  the main thread sees a stop only between collector ticks. A stop during
  the load abandons it. The load only builds the graph in memory. A request
  for the skill graph waits until the load ends.
- **`tiny_http` is no longer a dependency of `horch`.** `ureq` is the only
  HTTP crate that a crate may have.
