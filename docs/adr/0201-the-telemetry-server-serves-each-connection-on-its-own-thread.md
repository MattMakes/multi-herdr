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
- **`tiny_http` is no longer a dependency of `horch`.** `ureq` is the only
  HTTP crate that a crate may have.
