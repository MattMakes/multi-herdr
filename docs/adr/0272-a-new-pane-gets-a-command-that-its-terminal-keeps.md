# A new pane gets a command that its terminal keeps

horch types a command into a new pane and does not know when the shell of that
pane starts to read. Until then the terminal collects the line. macOS keeps
1024 bytes of it and drops the rest, and also Enter, so the pane waits forever.
herdr can start a program without typing only in a new tab (`layout.apply`), not
in a split, and an operation must work on both pane hosts
([ADR 0003](0003-two-pane-hosts-behind-one-handle.md)).

So `workspace::typed_line::run_in_new_pane` types a command of at most 1000
bytes as it is. It writes a longer command to a file and types a short line
that reads the file. The file lies in the registry folder of the workspace,
where other panes can write. So the SHA-256 of the command is on the typed line,
as for the brief ([ADR 0268](0268-a-worker-starts-only-with-the-brief-of-its-spawn.md)).
The shell reads the file 1 time, compares the digest and runs the same bytes.
Another text starts nothing.

A wait for the shell is no repair: a pane host cannot say that a shell reads,
and a sleep only makes the fault rare.

## Consequences

- Each launch in a new pane goes through `run_in_new_pane`. A direct
  `pane_run` is only for a fixed short text.
- The limit counts bytes. A path with accents has more bytes than characters.
- The file has the mode 0600, because a command can hold a secret. The pane
  deletes it when it reads it, and horch deletes it when the host refuses the
  line. A pane that closes before its shell reads leaves the file. The sweep
  removes it with the registry folder.
- A short line runs `/bin/sh`, so the shell of the operator can be any shell.
  The line needs `sha256sum` or `shasum`.
- A registry path that makes the short line too long fails the launch with a
  message.
- PowerShell gets each command as it is. A Windows console has no such limit.
