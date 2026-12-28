- A state file that horch cannot read no longer counts as a missing file. horch
  names the file 1 time and says what you can do:
  - A damaged `quota.json` moves to `quota.damaged-<id>.json`, and horch writes a
    new one. A `quota.json` that horch cannot open stays as it is.
  - A Prime launch with a damaged launcher file keeps its daemon and its agent
    folder.
  - The shared Chrome keeps its files when its state file is damaged. When that
    Chrome does not answer, `horch browser stop` and `horch browser endpoint`
    refuse.
  - A damaged mail key stays, so horch does not send the same message 2 times.
