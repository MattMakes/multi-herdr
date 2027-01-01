- The frame time phases of `wf-unreal-game`, `wf-godot-game` and
  `wf-game-overhaul` no longer wait without an end for a quiet computer. They
  wait at most 10 minutes, measure with a control run, and write `not judged,
  computer busy` in place of a pass when the load makes a number useless.
