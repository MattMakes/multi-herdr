# Self-test and gotchas

## Self-test

```sh
node --check "<skill-dir>/scripts/render_frames.mjs"
node "<skill-dir>/scripts/render_frames.mjs" --self-test
node --check "<skill-dir>/scripts/assemble_master.mjs"
node "<skill-dir>/scripts/assemble_master.mjs" --self-test
```

It runs in a temporary directory and removes it after. It checks exact `.srt`,
`.vtt` and `chapters.txt` text, crop math, frame parsing, CFR H.264 encoding,
a full `--package` run on a synthetic master, and, when Chrome is present,
forward/reverse byte-identical frames, `.mp4` scene output, transparent
frames, the missing `__seekToFrame` failure, blur width at 1 and 8
subframes, parallel scenes, the scope check and the self-notes gate.

The `assemble_master.mjs` self-test builds a 3-scene project from colour
plates, 1 transparent text layer, a sine `mix.wav` and a `beats.json`. It
assembles the master and probes stream specs, frame count, duration, the
xfade blend, the overlay and the clip lookup order. It also checks the
off-beat failure, the failure on a short mix, `--pad-mix` and the exit `1` on
missing inputs.

## Gotchas

- `requestAnimationFrame` does not fire for the renderer's page. A scene that
  waits on it inside `__seekToFrame` hangs the render until the `60 s` CDP
  timeout. Make `__seekToFrame` synchronous or await only fonts and images.
- `yuv420p` needs even width and height. Crop windows are rounded to even.
- `xfade` needs both inputs at the same size, frame rate, pixel format and
  timebase. `assemble_master.mjs` normalizes every clip first (SKILL.md Step 3, item 1).
- An `.mp4` from `--scene` needs frames `0..N-1`. Sparse `--frames` lists
  write a directory.
- Exit codes: `0` success, `1` render or package failure, `2` usage error.
