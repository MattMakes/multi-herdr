---
name: godot-sound-design
description: "Use when you design, synthesize, mix, tune or review game sound effects in Godot 4.7 so that actions and rewards feel immediate and honest: research rules with their limits, a latency budget, offline procedural synthesis, buses, ducking, loudness targets, an event-to-sound map, an audit."
---

# Godot sound design for game feedback

Target engine: **Godot 4.7**. Every GDScript block is typed and parses on
4.7.2. The Python blocks use the standard library only. The pass marks and
their reasons are the contract. When a class, a setting or a default differs
in the project's engine version, find the current equivalent in that
version's class reference and keep the pass mark.

**Goal.** Every player action and every real reward is heard on the frame of
its event, at an honest size and a controlled loudness, and a report proves
it with a measured value per check.

This skill decides **what** a feedback sound is and **how loud, how long and
how fast** it plays. `godot-audio-system` owns the engine side: players, the
bus API, pools, music. Read both when you build the sound of a game.

`godot-game-audio` also makes seeded procedural sound effects, reports on the
files and measures loudness. The split: that skill owns the project audio
pipeline (the generator, the file report, the played-mix measure, music
sets), and this skill owns the feedback rules, their pass marks, the latency
budget, the event-to-sound map and the review. Workflow step 4 says which
generator to use.

## What the research shows

Each rule carries a tag: **research** (a study supports it), **standard** (a
published specification sets the number) or **practice** (common game-audio
practice, not tested by these studies). Studies support rules 1, 2, 4 and
5. What each study shows and does not show:
[references/research.md](references/research.md). Never cite a study for a
claim that the file lists under "does not show".

## The rules

Each rule has a pass mark that [the review](references/review-checklist.md)
checks. This list is the summary: where a number here and a row of the
review differ, the review decides.

1. **Same frame** (research). The sound plays inside the event handler. No
   `call_deferred`, `await` or `Timer` before `play()`. Pass: 0 frames from
   event to `play()`.
2. **Sharp onset** (research, indirect). Leading silence at most 1 ms; the
   sound reaches 20 dB under its peak within 5 ms.
3. **Low output latency** (practice). `audio/driver/output_latency` at most
   15 ms on desktop; `AudioServer.get_output_latency()` at most 30 ms; press
   to ear at most 50 ms on wired output.
4. **Honest rewards** (research). The reward tier comes from the net gain,
   never the gross payout. A net loss or zero gain plays no reward sound. A
   higher tier is never quieter or shorter than a lower tier.
5. **Every action speaks** (research). Every player action that changes the
   world has a character sound (a sound that the player character's action
   makes).
6. **Length follows rate** (practice). The faster an event repeats, the
   shorter its sound: 30 to 90 ms above 8 events per second, up to 400 to
   1000 ms for a rare reward. All 5 rate rows: feedback-design section 2.
7. **Variation against fatigue** (practice). A cue that plays more than once
   per second varies by +/- 0.5 to 1 semitone and +/- 1 to 2 dB. A cue that
   carries a value (tier, combo step) does not vary.
8. **Escalate on a scale, then cap** (practice). A combo steps up a
   pentatonic scale, stops at 1 octave (5 steps) and resets on a break.
9. **Bad news is quieter** (practice). Losses and breaks are lower, duller and
   quieter than the smallest reward. Nothing startles.
10. **Buses and slots** (practice). Every player uses a category bus. Each
    group has a frequency slot. The Master bus has a hard limiter at -1 dB.
11. **Loudness** (standard). Session: -24 LUFS +/- 2 (TV, speakers) or -18
    LUFS +/- 2 (handheld, laptop); true peak at most -1 dBTP. Planned
    feedback stays inside about 10 LU, from -28 to -18 momentary LUFS.
12. **Voices and ducking** (practice). Cap each cue at 2 to 4 voices (at
    most 3 above 8 events per second, 1 for rare rewards). Rewards duck the
    loops by 3 to 6 dB with a sidechain
    compressor. Silence before a big reward gives contrast.

## Sound identity

The rules fix timing, onset, honesty, loudness and length by rate. They do
not say what this game sounds like. That part is free, and you decide it
unless whoever gave you the task stated an identity or a reference game:

- Write 2 or 3 words for the character of the sound (for example "woody,
  warm, small"), taken from the art and the theme of the game.
- Pick 1 key for the tonal sounds and a palette of materials or timbres.
- Timbre, scale, chord, layering and the design of each recipe are yours.
  The recipes in synthesis.md are starting points: change them until the set
  fits the identity, and keep the pass marks.

Write the identity and its reason at the top of the report. "Taste" in the
fix order means: the sounds fit this identity.

## Pick the reference

| Task | Read |
| --- | --- |
| Cite a study, check a claim, explain a rule | [references/research.md](references/research.md) |
| Make sounds start on time; measure latency | [references/latency.md](references/latency.md) |
| Design one feedback sound: shape, length, variation, rewards, combos | [references/feedback-design.md](references/feedback-design.md) |
| Make the sounds with a script; measure the files | [references/synthesis.md](references/synthesis.md) |
| Buses, loudness targets, EQ slots, voices, ducking, mix capture | [references/mixing.md](references/mixing.md) |
| Connect the event bus to sounds through a data table | [references/event-sound-map.md](references/event-sound-map.md) |
| Audit a game's sound and report pass or fail | [references/review-checklist.md](references/review-checklist.md) |

## Workflow

**New sound set.** Each step ends with its check.

1. Read research, then feedback-design.
2. List the events (review-checklist section 1) and their rates (section 4).
   No event bus yet: build it first with `godot-event-bus`. No bot or
   session that can run: estimate each rate from the design, mark it
   "estimate", and confirm it with `EventRateCounter` when a session can
   run. Check: every event is marked player action, reward, bad news, world,
   UI or silent, and has a rate.
3. Write the sound identity (above). Check: the words, the key and the
   palette are written.
4. Make the files. Search the project for a seeded script that renders the
   sound files (`godot-game-audio` builds one: a recipe per cue, an
   output-folder argument and a file report `wav_report.py`). Found: keep it
   and its report, make the files with it, and check its output against
   rules 2, 6, 7 and 11. Not found: write the script from synthesis.md.
   Either way, measure the files with `sfx_report.py` (synthesis section 4).
   Check: 2 runs give byte-identical files, and the rows of review-checklist
   section 2 pass.
5. Build the bus layout (mixing section 1) and the event-to-sound map.
   Check: the contract test (event-sound-map section 5) exits 0.
6. Run the review.

**Tune an existing game.** Run the review first. Fix in this order: honesty,
latency, loudness and masking, repetition, taste. Measure again after each
change, and record the before and after values. A row that still fails
after 2 fix attempts stays FAIL in the report, with what you tried.

**Review only.** Run the review, write the report with the ordered fixes,
and change no file.

**Finish.** Commit the sound files, the generator or synthesis script, the
bus layout and the map in 1 commit. Then write the report below and hand it
to whoever gave you the task.

## Done when

- Every check of review-checklist steps 1 to 3 passes, or its row is FAIL
  with the reason you could not fix it.
- Every windowed check of step 4 and the listening of step 5 has a value, or
  "not run" with the reason.
- The report is written. A FAIL row with its reason is a valid result; a
  "pass" for a check you did not run is not.

## Other skills own these parts

| Need | Skill |
| --- | --- |
| Players, bus API, voice pool code, music, spatial audio, settings sliders | `godot-audio-system` |
| The project audio pipeline: seeded generator, file report, played-mix measure, music sets | `godot-game-audio` |
| The event bus that the sound director (the 1 node that plays every sound) listens to | `godot-event-bus` |
| `SoundCue`, `SoundMap` and `RewardTiers` as data resources | `godot-resource-pattern` |
| Visual feedback that matches the sound (flash, shake, particles) | `godot-particles-vfx`, `godot-tween-animation` |
| Rewards, currency and payouts that define the net gain | `godot-economy-system` |
| Headless test runs and the check sequence | `godot-build-verify`, `godot-testing` |

## Prove it

- **No audio device needed (headless).** The map contract test
  (event-sound-map section 5) and the asset measurement (synthesis section
  4). Run both.
- **Windowed run on the target machine.** Latency, session loudness, true
  peak and duck depth. Without that machine, write "not run (needs a
  windowed run on the target machine)". Integrated session loudness needs a
  BS.1770 meter with gating; `sfx_report.py` gives only the maximum
  momentary value. Without such a meter, write "not run (no gated BS.1770
  meter)".
- **A person.** The listening list of review-checklist section 5. Write
  "not run (needs a human listen)" and hand over the list.

## Report

Use the format of review-checklist section 6: 1 row per check with the
measured value, the pass mark and the result. Write "not run" with the
reason for a check you did not run. When a task does not say the platform,
use the -18 LUFS handheld target and ask once about the -24 LUFS option. Ask
whoever gave you the task, with your recommendation. If the task names a way
to ask during the run, use it (for example 1 `QUESTION:` message to the
orchestrator of a fleet run). With nobody to ask, put the question at the
top of the report. Do not wait for the answer before you continue.
