- The `video-motion-match`, `video-render` and `video-capture` skills now list
  each needed step as a numbered step in its place: the fidelity choice before
  the measurement, the mix length before the assembly, the self-notes before
  the publish pack, the action list before the take, and the telemetry counts
  in the report.
- `arrange.py` of the `sound-sourcing` skill now needs the cue list:
  `--cues out/cues.json`. Without it the script stops with a clear message.
- `mix.py` of the `sound-sourcing` skill now needs the bar grid of the music:
  `music.grid`, the report that `arrange.py --out` writes. For a track with no
  steady beat, or a film with a finished edit, set `music.grid_ok` to the reason.
- `assemble_master.mjs` of the `video-render` skill now fails on an audio mix
  that is more than 1 frame shorter than the film. Before, it filled the gap
  with silence. Pass `--pad-mix` when the film ends in silence on purpose.
- The ducking command of the `video-audio` skill no longer loses a random part
  of the end of the mix, up to 1.3 s.
