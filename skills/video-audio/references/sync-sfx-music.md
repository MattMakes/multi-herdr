# Sync sheet, SFX and music edit

## 3b. Sync sheet

`video-motion`, `video-character` and the critic read word times from `audio/sync-sheet.json`. Write it after steps 2 and 3. It needs the final
scene `start_sec` and the beats:

```bash
python3 "<skill-dir>/scripts/sync_sheet.py" --timeline timeline.json \
  --audio-dir audio --beats audio/beats.json --out audio/sync-sheet.json
```

It splits each voice file into phrases with `ffmpeg silencedetect` and gives
each word a time in proportion to its syllables (`"timing": "estimated"`).
Add `--whisper-model <file>` only when a whisper.cpp binary and model are
already on disk (`"timing": "measured"`). WhisperX words and librosa beats: `references/measured-tools.md`. Run it again after a voice file or scene start changes.

## 4. SFX

Sources, in this order: (1) procedural `lavfi` recipes (`sine`, `anoisesrc`,
`aevalsrc`, `afade`, `aecho`, `biquad`) rendered into `audio/sfx/`; (2) CC0
samples that the project already has in `audio/sfx/*.wav`.

Cue sources:

- `captures/<scene-id>.json` `clicks[].t_sec` -> `click`, and `keys[].t_sec` ->
  `key`. Absolute time is `scene.start_sec + t_sec`.
- `timeline.json` `scenes[].transition_out` -> `whoosh` or `whip`, centred on the cut.
- Callout reveals -> `chime` or `pop`. The CTA or hero drop -> `riser` + `impact-sub`.

Write every cue to `audio/sfx-cues.json` with all 6 fields, as
`{ "time_sec", "kind", "scene_id", "gain_db", "sync", "start_sec" }`. Place
each effect by its measured sync point, not by its first sample: run
`check_audio.py --measure-sfx audio/sfx`, then set
`start_sec = time_sec - <onset, peak or end of the file>`. A riser ends on
the drop (`sync: end`). Build the SFX bus with 1 `adelay` of `start_sec` per cue.
Keep SFX `12-20 dB` under the voice, fade every edge, and use 1 key sound per `60 ms` at most.

## 4b. Music edit

Only for a film with a music bed. Lock the picture first: the beat grid of
step 3 only plans cuts. Then follow `references/music-laid-last.md`:

1. Write `audio/music-edit.md`: 1 row per edit (source, section, source in,
   source out, film in, film out, edit type, crossfade ms).
2. Build the continuous bed `audio/music.wav` from 1 script: edits on
   downbeats at 4-bar or 8-bar phrase boundaries, no stop for a picture cut.
3. Run the gate:

```bash
python3 "<skill-dir>/scripts/check_music.py" audio/music.wav audio/beats.json \
  --edit-plan audio/music-edit.md --out audio/music-continuity.json
```

Exit `0`: every join and every `film in` passes. For a series song grid, run
`check_music.py <song.wav> --write-grid <series-root>/music/grids/<song-id>.json`
(`references/sync-and-placement.md`).
