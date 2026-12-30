- A Codex pane, its check and its sweep can no longer reach the Unix sockets of
  the host.
- Commands in a Codex pane reach the network through the proxy of Codex.
  `cargo`, `gh`, `git` over https, `npm`, `node`, `curl` and Python work. A
  program that ignores the proxy variables gets no network.
- On Linux, a command in a Codex pane cannot open a Unix socket of its own, and
  `git` over ssh fails there. `horch ledger finish` still pushes. A check that
  fails on a refused operation names the socket limit.
