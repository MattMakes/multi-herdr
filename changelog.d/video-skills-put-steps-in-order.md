- The `video-motion-match`, `video-render` and `video-capture` skills now list
  each needed step as a numbered step in its place: the fidelity choice before
  the measurement, the mix length before the assembly, the self-notes before
  the publish pack, the action list before the take, and the telemetry counts
  in the report.
- `arrange.py` of the `sound-sourcing` skill now needs the cue list:
  `--cues out/cues.json`. Without it the script stops with a clear message.
- The ducking command of the `video-audio` skill no longer loses a random part
  of the end of the mix, up to 1.3 s.
