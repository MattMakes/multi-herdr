- A worker starts only with the brief that its `horch spawn` wrote. If the
  brief changed, or if a different version of horch started the pane, the worker
  does not start, and the message says how to start it again.
- The complexity sweep of `horch ledger finish` runs its tools in the sandbox of
  a Codex worker's pane, as the check does. When the sandbox stops a tool, the
  step fails and shows the error of the tool. The GDScript analyser always runs
  from the copy inside `horch`.
