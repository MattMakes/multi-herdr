# A new pane gets a command that its terminal keeps

horch types a command into a new pane and does not know when the shell of that
pane starts to read. Until then the terminal collects the line. macOS keeps
1024 bytes of it and drops the rest, and also Enter, so the pane waits forever.
herdr can start a program without typing only in a new tab, not in a split, and
an operation must work on both pane hosts
([ADR 0003](0003-two-pane-hosts-behind-one-handle.md)).

So horch types a short command as it is, writes a longer one to a file, and
types a short line that reads the file (`workspace::typed_line`). Other panes
can write the folder of that file, so the typed line holds the SHA-256 of the
command, as for the brief
([ADR 0273](0273-a-record-about-a-pane-is-checked-before-horch-uses-it.md)).
The shell reads the file 1 time and runs the bytes that it compared.

A wait for the shell is no repair: a pane host cannot say that a shell reads,
and a sleep only makes the fault rare.

## Consequences

- Each launch in a new pane goes through `run_in_new_pane`. A direct `pane_run`
  is only for a fixed short text.
- The limit counts bytes. A path with accents has more bytes than characters.
- The file has the mode 0600 and is deleted when it is read, because a command
  can hold a secret. A pane that closes before its shell reads leaves the file
  to the sweep.
- The shell of the operator can be any shell. The line needs `sha256sum` or
  `shasum`.
- A registry path that makes the short line too long fails the launch with a
  message.
- PowerShell gets each command as it is. A Windows console has no such limit.
