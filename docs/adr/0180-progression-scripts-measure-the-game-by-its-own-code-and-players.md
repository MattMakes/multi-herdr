# Progression scripts measure the game by its own code and players

The progression scripts under `skills/incremental-game-design/scripts/`
read balance from the game as it is built. They take the game's own
automated players and texts as evidence, and they follow the game's choices
and do not tune their own.

## Consequences

- The simulation reproduces the purchase choice of the measured game's own
  pacing buyer. It follows that GDScript buyer and is not tuned on its own.
- The scan keeps the texts of the tests and tools folders for the catalog,
  unlike the rest of the scan, because the automated players of a Godot
  game (pacing buyers, reset rules) live there.
- The bench inventory lists each player-visible text that holds a digit.
  Such a text can hold a copy of a balance number ("+25% pot value per
  level") that the number ledger does not see and that would show the old
  value after tuning. A person accepts each one with a reason, or builds
  the text from the data. Format specs and short codes ("%.2f", "F2") are
  left out.
- The role of a balance number comes from the first rule that matches its
  name, so the order of the rules matters. A name that does not tell the
  role gets the role None, which means "balance, role unknown".
- The window before a play-log event is longer than the heartbeat period of
  the log, so it always covers 1 heartbeat sample.
- Each ladder wall sits a little below its computed value, so float
  rounding of the requirement never lifts it above the value that the
  player reaches at the target time.
