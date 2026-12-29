# A worker cannot forge the role its messages carry

The `[<role>]` tag is the 1 trust boundary of the messaging channel: a
worker line carries a `[<role>]` tag, and everything else is the human
operator. So horch, not the worker, decides the tag. A worker's message
always starts with its own tag, even when the worker forgot it.

A sandboxed pane gets its role from its parent process, never from the pane.
The agent of a `horch_access: report` pane
(`docs/security/sandboxed-pane-horch-access.md`) reaches no horch state: no
state root, no ledger folder, no relay or herdr socket. Its `horch worker`
parent runs outside the sandbox and serves 1 Unix socket for the life of the
agent, and the `horch` CLI in the pane talks only to that socket. The parent
runs each request as `horch` with the identity of the brief in the
environment, never the pane's, so a sandboxed agent cannot act as another
role.

## Consequences

- A long message is not typed into a pane. It is spooled to a file, and the
  pane gets 1 short tagged line that names the file. A short line is far
  less exposed to a busy TUI splitting it, and even a split one starts with
  the tag.
- Spooled messages are kept in 1 directory per workspace. A fleet never
  lists another fleet's messages, because role names repeat across fleets.
- The report socket takes 1 small JSON request per connection, with 3 verbs:
  record progress for the parent's own worker row, tell the brief's
  controller or report target with the brief's role as the tag, and run
  `horch done` for the parent's own record. Any other verb, key or target is
  refused.
- An empty reply counts as success only for `done`: a `horch done` that
  works closes the pane, and the parent dies with it before it can answer.
- The guard of the report server is held in a named variable until the agent
  exits. Dropping it, for example by binding it to `_`, removes the socket
  at once.
