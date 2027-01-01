---
name: godot-game-audio
description: >-
  Make, wire and measure a Godot game's audio by numbers: seeded procedural sound effects and
  ambient loops that render the same bytes each time, a file report (length, LUFS, peak, onset,
  leading silence, loop seam), a bounded audio autoload with tests, a played-mix loudness
  measure from Movie Maker recordings (integrated LUFS, true peak, momentary max, duck depth),
  and music sets made by script or by an AI music web service that must loop, hit loudness and
  tempo targets and render deterministically. Use it whenever someone wants to add or change
  sound effects, generate SFX in code, fix a click at a loop seam, tune buses, ducks or a
  limiter, check that the mix is too loud or too quiet, re-check audio review findings, or add
  a soundtrack or a second music set, even if nobody says "loudness" or "procedural audio".
---

# Game Audio

Goal: every generated sound is a build product with numbers. A seeded script makes the files, a
report proves each file meets its rules, and a recording of the real played mix proves the buses
meet their targets. Numbers catch regressions that ears miss; a human listen pass judges the
rest.

Written against **Godot 4.7**. The goals do not depend on the version: if a flag or an import
format differs in the project's engine, keep the goal and find the current way in
`godot --help` or that version's docs.

Done when: 2 renders have equal hashes and old files keep theirs; each file passes its report
rules; the audio tests and the full suite pass; a mix change has a PASS or FAIL table; the
listen checklist is written and reported as open.

Terms:

- **Audio contract**: the project's one file of audio rules: file names, buses, a target per
  cue and per bus, the size budget and the loop name rule. Its **owner** is the audio lead, or
  whoever gave you the task when the project has no lead.
- **LUFS**: loudness unit. Integrated (gated) = the whole-file average without the quiet
  parts. Momentary max = the loudest 400 ms.
- **True peak**: the peak between samples too; a sample peak is the largest sample only.
- **Autoload**: a script node that the engine loads once for the whole game.
- **Headless**: a run with no window and no audio device.

## When to use

- You add, change or remove a sound effect or an ambient loop that a script generates.
- You wire a new game event to a sound, or change the audio autoload.
- You tune buses, ducks (sidechain compression), a limiter, or bus volumes.
- An audio review found problems, and the fixes landed. You must re-check them.
- You add a music set, edit album tracks to fit the game, or generate music with a web service.
- A loop clicks, a cue starts late, or a file plays at the wrong length.

## When not to use

- The game uses only recorded or licensed sound files and you do not change them. Use the mix
  section only.
- You need audio design taste (what a cue should feel like). Numbers check a design; they do
  not make one.
- You need middleware such as FMOD or Wwise. The rules still apply, but the wiring differs.

## Method

For scripted sound effects and ambient loops. Each step names the check that proves it.

1. **Find or write the audio contract.** Check: you can name the file, and it has a target for
   each cue and bus you touch. For a missing value, take the pass mark from the rules of
   `godot-sound-design` or ask the owner, and record it in the contract. Do not invent one.
2. **Write the sound list.** List each event, its cue name and the code site that plays it.
   Agree the event contract with the owner of the code that sends the game's events: a
   one-shot carries a sound id and a position; a loop has an on event and an off event. Check:
   the sound names in the list match the names that the code uses. The names are the contract
   between builders, so do not rename them casually.
3. **Snapshot the current files.** Hash every existing sound file, or copy the
   folder to a "before" folder. Run the file report on them and keep the table. Check: you
   have a hash list and a before table. On a new project with no generator and no sound files,
   skip this step and the next, and build the generator from "Artifacts to build".
4. **Prove the generator is deterministic before you edit it.** Run the generator once with no
   edits. Check: version control shows no change to any committed sound file. If files change,
   the generator is not seeded; fix that first, or every later diff lies.
5. **Write a failing file test.** The test expects the new files to exist and to pass the file
   rules. It finds loops by the contract's one name rule (for example a `loop_` prefix), not
   by a hand-kept table, so a new loop does not break 2 tests. Check: the test fails for the
   right reason (the file is missing).
6. **Add the recipes.** Give every noise source a fixed seed (for example seed by the cue
   name). Add new recipes in a new file or at the end of the old one, so old seeds do not
   shift. Normalize each cue to its loudness target and clamp the peak under a ceiling.
   Render loops as circular buffers, so the end flows into the start.
7. **Render twice and compare.** Render into 2 empty folders and compare the bytes. Check: the
   2 hash lists are equal, and every old file keeps its old hash. Only new or intentionally
   changed cues may differ.
8. **Run the file report at the real sample rate.** Read the rate from the file header; never
   assume 44.1 kHz. Check each report field against the cue's limit in the audio contract:
   - `length_ms` within its budget;
   - `integrated_lufs` within the tolerance of its target, and `peak_dbfs` under the ceiling;
   - `leading_silence_ms` under 1 for a one-shot, so the sound lands on the event frame;
   - `onset_ms` under the limit for impact cues (a sharp onset);
   - `end_dbfs` under the limit for a one-shot, so it does not click when it stops;
   - for a loop, the seam rules in `references/loop-seam.md`.
   Fix each recipe that breaks a rule and run the report again.
9. **Wire the cues in one audio autoload.** Only that autoload creates players; check with a
   grep for player nodes elsewhere. Use a bounded pool of players, so a burst of events cannot
   grow the node count. Create 0 players when the game runs headless, so tests and bots stay
   quiet and cheap. Read each loop end from the stream length at run time, not from a
   constant: a compressed import (for example QOA) can change the frame count. Write runtime
   tests: each event reaches the right player, the pool stays at its bound, an unknown id
   plays nothing, and headless mode has 0 players.
10. **Import twice.** Run the editor import headless (flags: see `godot-headless-runs`), then
    run it again. Judge only the second pass, because a new file can fail to load on the first
    pass. Check: each loop's `.import` file keeps its loop setting.
11. **Run the whole audio test folder, then the full suite.** A focused file test can pass while
    a rule in another audio test fails (for example onset or last-sample rules).
12. **Leave the listen pass open.** Write a listen checklist: each new cue, what to listen for,
    and where it plays. Report the human listen pass as open, not as done. Every audio task
    ends with a listen checklist: a task that only measures or tunes the mix lists each bus,
    duck or limiter change and the scene to hear it in; a music set uses the last step of
    `references/music-sets.md`.

## When blocked

- A tool is missing (ffmpeg), or no window is available for a recording: try 1 other way, then
  report that check as "not measured" with the reason. Never report it as passed.
- A target, a limit or an approval is missing: ask the owner of the audio contract once, with
  your recommended value. With nobody to ask, use that value, mark it "not approved" in the
  contract and in your result, and continue.
- The generator is not deterministic and not yours to fix, or a rule fails after 2 fix
  attempts: stop that cue and report the numbers and what you tried to who gave you the task.

## Measure the played mix

File numbers do not prove the mix. Record the real game with Movie Maker mode (the engine
renders video and audio offline to a file) and meter the play part against the bus targets in
the audio contract. The steps are in `references/played-mix.md`.

## Measure a loop seam

A loop seam is the join where the last sample of a loop plays next to the first. The steps and
the 2 ratio rules are in `references/loop-seam.md`.

## Music sets

A music set is a group of tracks for areas, fights and menus, made by script, from edited album
tracks or by an AI music web service. The steps and the web service rules are in
`references/music-sets.md`. The web service rules stop the work at each CAPTCHA and at any
paid step until the user answers.

## Pitfalls

The most common rows are below; the full table is in `references/pitfalls.md`.

| Symptom | Cause | Fix |
| --- | --- | --- |
| A 48 kHz file reports 9 % too long | The report tool assumed 44.1 kHz | Read the rate from the header, or pass it |
| A one-shot feels late | Leading silence (for example 36 ms) in the recipe | Trim the start under 1 ms |
| WAV seams pass but the game clicks | Codec error at the edges of the encoded file | Measure the decoded file; render again |
| The mix recording is all zeros | A real-time record effect on a multi-channel device | Use Movie Maker mode |
| Reward tiers do not rise in loudness | Gated loudness on short cues; peak normalization | Use momentary max; normalize by loudness |

## Artifacts to build

- **Sound generator script.** Seeded synthesis helpers (oscillators, noise, envelopes,
  filters), one recipe per cue, a loudness normalizer with a peak ceiling, and an output
  folder argument so you can render twice.
- **File report.** One JSON line per file. `references/script-wav_report.md` holds a
  standard-library version. Copy the block into a file `wav_report.py` and run
  `python3 -I wav_report.py --selftest` first.
- **Hash compare.** It hashes 2 render folders and prints each file that differs.
- **Audio autoload.** As in "Wire the cues in one audio autoload", with one-shot and loop
  entry points.
- **Audio tests.** The file tests and the runtime tests of the Method.
- **Mix capture scene or script.** It plays a fixed scene under Movie Maker mode and writes an
  event log with timestamps, so the meter can cut the play part.
- **Mix meter.** The PASS or FAIL table of `references/played-mix.md`.
- **Music config or brief.** Cue to source, tempo scale, loop start, area tempo and key family.
- **Takes index.** For a web service: cue, prompt id, take links and the chosen take.
- **Audio contract, listen checklist and recheck file.** The last 2 hold one row per cue or
  review finding, with a result.

## Related skills

- `godot-headless-runs`: the safe flags and cleanup for headless imports and tool runs.
- `godot-test-loop`: the test loop, how to prove a test can fail, and the finish gate.
- `godot-visual-verification`: windowed captures; a Movie Maker recording needs a window too.
- `godot-feature-seams-and-saves`: ship a new music set behind a settings choice and a data seam.
- `godot-release-and-store`: the trailer and store audio use the same loudness numbers, and its
  music-bed seam check calls "Measure a loop seam" in this skill.
- `godot-fleet-game-dev`: shared-file waits, shell pitfalls and when to ask before a paid step.
- `godot-sound-design`: what a feedback cue is, and its loudness, length and latency rules.
- `godot-audio-system`: the engine side: players, the bus API, pools and music. Where both
  skills describe pools or buses, "Wire the cues in one audio autoload" wins for the game's
  autoload; use `godot-audio-system` for the engine API inside it.

## References

- `references/played-mix.md`: record and meter the played mix, or tune buses.
- `references/loop-seam.md`: check a loop seam, on a WAV or on an encoded file.
- `references/music-sets.md`: add a music set or use an AI music web service.
- `references/pitfalls.md`: a symptom that is not in the short Pitfalls list.
- `references/script-wav_report.md`: the file report script.
