# horch doctor reports host problems that would stall a pane

`horch doctor` prints what horch finds about the host tools a teammate
needs, so a worker in an unattended pane does not stall or report
`BLOCKED:` at its first step. Each problem is reported with its fix. The
precondition that every launch recipe shares does not validate the roster:
a roster warning must never stop a fleet from launching, and roster
problems are reported only by `horch doctor`.

## Consequences

- Each tool check starts its child process with a scrubbed environment
  ([ADR 0064](0064-child-processes-get-a-scrubbed-environment.md)) and a
  time limit, so a tool that hangs becomes a warning and does not stop
  `horch doctor`.
- Claude loads any `herdr-*` entry in `<home>/.claude/skills` as an
  ambient skill whose text can name commands this horch lacks. The
  briefing horch compiles into each pane is canonical. The doctor warns
  about each such entry and removes nothing (TRF-10).
- A check exists for each stall that was seen. Without git-lfs in the
  fleet's git, a new worktree of an Unreal project holds LFS pointer files
  instead of assets. Without an LFS rule for `*.uasset`, the first asset
  commit puts binary bytes into git history permanently. Without a first
  launch of Xcode, the first build in a pane stalls at the licence prompt.
  A C# Godot project needs the Godot .NET engine and `dotnet`, because the
  standard engine cannot build or run C#.
- A launch and the doctor find a tool with the same lookup, so the doctor
  reports on the binary that the pane will run.
