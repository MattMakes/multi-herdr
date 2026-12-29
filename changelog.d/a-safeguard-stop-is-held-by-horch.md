- When a safeguard stops a Claude or Codex worker, `horch` now holds its task and asks
  you what to do. Before, the watchdog started the stopped work again after
  about 30 minutes, also with a fallback teammate. The task shows
  `safeguard stop: the operator decides` in `horch ledger status`. Release it
  with `horch ledger requeue T-<n> "<reason>"`.
