# The tuning bench never changes the running game

The tuning bench of `skills/incremental-game-design`
(`assets/godot/tuning_bench/`) simulates a game inside the running game,
and a simulation never changes the game that runs. A game with a pure core
runs on a thread with its own state. Every other game runs in a second
Godot process. The bench works only in a debug build, or when its settings
file allows a release build.

The sample game Lamp Road shows the pure core
(`assets/godot/sample_game/core/game_core.gd`): static functions only, over
a plain-data state. It uses no node, autoload, signal, file, clock or
engine random function, a random value comes from the seed in the state,
and a function changes only the state that the caller gives. This purity
lets the bench run the core headless, on a thread and in replays with the
same results, and the game then needs no adapter of its own.

## Consequences

- A core is step-size invariant: an auto-buy buys inside the step, at the
  time at which the currency is enough, so 1 long step gives the same
  purchases as many short steps. The session and the bench then step in
  large chunks.
- The core contract has no hold argument in `step`. A hold action adds a
  credit in `active` and uses it in `step`. The bench calls `step` and then
  `active`, so the hold of the bot comes 1 decision late.
- A game without a core gets a hand-written adapter and runs in the second
  process, with each autoload of the game. The adapter switches off each
  autoload that writes a file, reads a setting or reacts to an economy
  signal, and the self-check lists every file under `user://` that a
  simulation wrote or changed.
- An adapter extends the base script by path. The path works in a headless
  run of a project that the editor did not import. The class name does not.
- The command-line script starts its work in the first `_process` frame,
  not in `_init`, because each autoload of the game is ready only then.
- An action marked `"bot": false` is a free choice of the player that can
  repeat with no end (a selector, a switch, a click). The bot never does
  it. Without the mark such an action stops the run at the action limit.
- The bot compares 2 costs only within 1 currency.
- The bench has its own JSON parser. Godot's parser makes each number a
  float, and an integer number of the game must stay an integer after a
  control changes it.
- A node with an engine-made name is named by its class and its index below
  its parent in a text view, which is the same in each run.
