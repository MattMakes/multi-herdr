# Built-in teammates launch with fixed safety defaults

The launch builder sets some options of built-in teammates itself, and an
operator setting does not override them. These options keep commits clean
and keep a pipeline off a harness where it cannot run. A default that an
operator setting could override would hold only on the machines where
nobody set it.

## Consequences

- Operator request 2026-11-04: every built-in Claude teammate, orchestrator
  and fleet worker, launches with commit and PR attribution off. The
  default is forced, so an operator `attribution` text does not win
  (`hdf_05_every_claude_launch_turns_attribution_off`).
- No `video-*` seat may fall back to Codex. Chrome, ffmpeg and macOS `say`
  are not live-checked inside the Codex sandbox, so the pipeline would fail
  there. `crates/horch-core/tests/video_pipeline_wave.rs` pins it.
- The tests of the launch builder stub the sandbox programs that a Linux
  host needs, so the command builder runs on every host.
