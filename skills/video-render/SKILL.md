---
name: video-render
description: "Use when a video project pack has scenes, captures and a mastered audio mix and you must produce the final files - steps headless Chrome frame by frame through window.__seekToFrame into exact PNG frames and a CFR H.264 MP4, composites capture plates, HTML scene clips, Chrome-rendered caption overlays and audio/mix.wav into render/master.mp4 with beat-snapped transitions, then packages 16x9 / 9x16 / 1x1 exports reframed on focal_point and critical_regions, captions.srt, captions.vtt, chapters.txt, cover.jpg, preview.gif and preview.mp4. Gates the encoded files (loudness and true peak, frame counts, exact frame selection, audio length), writes timeline-master.json, follows the short and long format rules, re-renders HTML scenes per aspect at ?aspect=, and checks the revision scope and self-notes of a fix round."
---

# Video Render, Composite and Publish

Goal: turn a finished video project into `render/master.mp4` and the publish
pack, the same files on every run, and hand them on only after every gate
passes. This is phase 5 of the video pipeline. The video-qa skill checks the
result next (in a horch fleet the `video-critic` teammate runs it).

`<skill-dir>` is the directory of this SKILL.md. Every command runs from the
video project directory, the folder that holds `timeline.json`.

Tools: Node 22 or later (built-ins only), `ffmpeg` and `ffprobe` on `PATH`,
Google Chrome. `horch` is the CLI of the
agent fleet that ships this skill. The scripts find Chrome in this order:
`CHROME_PATH`, the output of `horch browser binary` (installs 1 if missing), the macOS default path.
With `horch` on `PATH`, a render first takes the fleet's browser lock
(`horch browser run-exclusive --hold`) and fails when it cannot.

## Order of a round, and done

A round is 1 render-and-review pass. A fix round is every round after the
first. Work in this order, not in step order:

1. Step 1 (scenes, determinism probe) and Step 2 (overlays).
2. Step 4.1: sample. Fix round: Step 4.2, the scope check, passes before Step 3.
3. Step 3: the master and its encoded gates.
4. First round only: Step 4.3, self-notes. Their fixes start a fix round at 1.
5. Step 5: publish pack, then the frame-count gate on every derived MP4.
6. Hand off: 1 message to whoever gave you the task. It lists each file in
   `render/`, `qa/self-notes.md` and every warning a script printed.

Done when: `timeline-master.json`, `render/raster-sizes.json` and every file
of the Writes column that the film's format needs exist. Every gate of
`references/encoded-gates.md` passed on the encoded files. The scope check
(fix round) and the self-notes gate exited `0`. The hand-off is sent.

When a command or gate fails, do not assemble, package or hand off past it:

- `timeline.json` timing (a cut off its beat): never edit it here. To its author (video-storyboard phase), then re-run the plan checker: `references/ffmpeg-compositing.md`, section 2.
- `audio/mix.wav` short or outside the loudness gate: to its author (video-audio phase).
- A scene that fails the probe or changes outside `--fix`: to the author of the scene or of the fix.
- Your own input (overlay page, a flag): fix and re-run, at most 2 times for 1 failure.
- Anything else, or an owner you cannot reach: whoever gave you the task.

Send a defect 1 time, with the command and its output. Who gave you the task
is who you ask: 1 time, with your recommendation. With nobody to ask, record
the question in your result and continue with the steps it does not block.

## Inputs and outputs

| Reads | Writes |
|---|---|
| `timeline.json` (`meta`, `scenes[]` with `start_sec`, `duration_sec`, `transition_out`, `focal_point`, `critical_regions`, `narration`, `caption`, optional `title`) | `render/scenes/<scene-id>.mp4` (one clip per HTML scene) |
| `scenes/<scene-id>/index.html` (exposes `window.__seekToFrame`) | `render/overlays/<name>/frame_%06d.png` (transparent text layers) |
| `captures/<scene-id>.mp4` (browser plates) | `render/master.mp4` |
| `audio/mix.wav`, `audio/beats.json` (`bpm`, `beats_sec`, `downbeats_sec`) | the publish pack in `render/`: every file of the Step 5 table |

## Step 1 - render each HTML scene frame by frame

```sh
node "<skill-dir>/scripts/render_frames.mjs" --scene scenes/s01-hook/index.html \
  --out render/scenes/s01-hook.mp4 --fps 60 --width 1920 --height 1080 --duration 3.30
```

What the script does, in order:

1. Starts Chrome with `--headless=new`, software raster (`--disable-gpu`),
   `--force-device-scale-factor=1`, `--force-color-profile=srgb`,
   `--font-render-hinting=none`, `--disable-lcd-text` and no background
   throttling. It drives Chrome over the DevTools Protocol.
2. Sets the viewport to exactly `--width` x `--height` at scale 1.
3. Waits for the load event, `document.fonts.ready` and `decode()` on every
   `<img>`. A broken image fails the render.
4. Fails unless `typeof window.__seekToFrame === "function"`.
5. For each frame `k`, awaits `window.__seekToFrame(k, fps)`, then captures a
   PNG of the viewport. Wall-clock time never enters the frame.
6. For an `.mp4` out, encodes the PNGs at a constant frame rate with
   `libx264 -preset slow -crf 16 -pix_fmt yuv420p -profile:v high
   -level:v 4.2 -g <fps> -bf 2`. For a directory out, keeps
   `frame_%06d.png` files, named by frame index.

Frame count comes from `--frames`, else `--duration` x `--fps`, else
`window.__videoMeta.duration`.

| Flag | Meaning |
|---|---|
| `--frames 120` | frames 0 to 119 |
| `--frames 0,15,30` | only those frames. For 1 frame, end with a comma: `30,` |
| `--reverse` | capture in descending order, same file names |
| `--transparent` | clear page background, RGBA PNGs (frames directory only) |
| `--subframes 8` | motion blur: average 8 seeks per frame (1, 2, 4 or 8) |
| `--raster-sizes f.json` | also write image natural vs drawn sizes |

Render all HTML scenes in parallel workers:
`render_frames.mjs --scenes timeline.json --out-dir render/scenes [--subframes 8]`.
It also writes `render/raster-sizes.json` for the video-qa `raster_upscale`
check: `references/raster-sizes.md`. Review renders and probes use 1 subframe, the final master 8 for smooth
motion: `references/blur-parallel-revision.md`.

Tail handle: every clip is `transition_out` seconds longer than
`duration_sec`, so the next transition has frames to blend (Step 3).

Determinism probe for video-qa, cold forward and then warm reverse:

```sh
node "<skill-dir>/scripts/render_frames.mjs" --scene scenes/s01-hook/index.html --out qa/fwd --frames 0,15,30,45,59
node "<skill-dir>/scripts/render_frames.mjs" --scene scenes/s01-hook/index.html --out qa/rev --frames 0,15,30,45,59 --reverse
```

Same-named files in `qa/fwd` and `qa/rev` must be byte-identical. If they are
not, the scene keeps state between seeks. Fix the scene, not the renderer.

## Step 2 - render all on-screen text in Chrome

Every caption, label, lower third and title card is an HTML page that Chrome
renders, so text has the fonts and layout of the scenes and is the same on
every run. Never use the `ffmpeg` `drawtext`, `subtitles` or `ass` filters,
even when the local `ffmpeg` has them.

1. Write `scenes/overlay-captions/index.html`, whose `__seekToFrame(k, fps)`
   shows the caption for time `k / fps`. You write it and decide its look,
   inside `DIRECTION.md` (the film's palette, type scale and motion grammar,
   at the project root). The fixed constraints of every text layer:
   `references/ffmpeg-compositing.md`, section 5.
2. Render it for the full film with `--transparent --out render/overlays/captions`.
   Step 3 composites it.

## Step 3 - assemble render/master.mp4

1. Read the mix length:
   `ffprobe -v error -show_entries format=duration -of csv=p=0 audio/mix.wav`.
   A mix shorter than `meta.duration_sec` by more than 1 frame is an audio
   defect: send it back and do not assemble.
2. Assemble:
   `node "<skill-dir>/scripts/assemble_master.mjs" --master timeline.json --out render/master.mp4`.
   `--pad-mix` is only for a film that ends in silence on purpose.
3. Run the gates of `references/encoded-gates.md` on the encoded master. They include the check of `timeline-master.json`, which the script writes next to `timeline.json`: never write it by hand. Continue only when all pass.

The script reads, relative to the folder of `timeline.json`:

- Scene clip, first match wins: `render/scenes/<scene-id>.mp4` (Step 1),
  then `captures/<scene-id>.mp4`.
- Every `render/overlays/<name>/` sequence (Step 2), back to front in name order.
- `audio/mix.wav` and, when present, `audio/beats.json`: every scene start
  after the first must be within `1` frame of a beat or downbeat. A miss
  fails. The script never shifts a cut.

A missing clip or mix exits `1` with a list of each missing path. The script
prints a JSON report: `frames`, `duration_sec`, `mix_sec`, `beat_checked`,
`master_timeline`, the source and transition of each scene, and the overlays.
Normalizing, transitions, encode settings and the filter graph:
`references/ffmpeg-compositing.md`.

## Step 4 - self-notes and revision scope

Flags of `render_frames.mjs`. Rules and formats: `references/blur-parallel-revision.md`.

1. Every round, after Step 1: `--scenes timeline.json --sample --out-dir qa/scope/round-<n>`.
2. Fix round, before Step 3: `--scope-check timeline.json --before
   qa/scope/round-<n-1> --after qa/scope/round-<n> --fix <ids>`. A changed
   scene outside `--fix` fails with its id.
3. First round, before Step 5: watch the master and write
   `qa/self-notes.md`, 3 or more timestamped notes. Send all the fixes in 1
   message, 1 time.
   Gate: `--self-notes qa/self-notes.md --timeline timeline.json`. When the gate fails, correct the note lines it names and run the gate again. That is not a second self-notes round.

## Step 5 - publish pack

```sh
node "<skill-dir>/scripts/render_frames.mjs" --package timeline.json \
  --master render/master.mp4 --out-dir render [--aspects 16x9,9x16,1x1] \
  [--cover-sec 2.1] [--scene-clips render/aspect]
```

It writes (the text files are the same on every run):

| File | Rule |
|---|---|
| `captions.srt`, `captions.vtt` | 1 cue group per scene from `narration` (else `caption`). At most 2 lines of 42 chars per cue. A long scene splits into cues sized by word count. |
| `chapters.txt` | `M:SS Title` lines. Scene 0 at `0:00`, then every scene with a `title`. With no titles, every scene. |
| `cover.jpg` | `1920x1080` frame at `--cover-sec`, default 75% into the first `hook` scene |
| `preview.mp4` | Full film, muted, `1280 px` wide, with the master frame count |
| `preview.gif` | `5 s` from the hook start, `15 fps`, `480 px` wide, looping |
| `16x9.mp4`, `9x16.mp4`, `1x1.mp4` | `1920x1080`, `1080x1920`, `1080x1080`, master codec settings |

Reframing, per scene and per aspect:

1. If `--scene-clips <dir>/<scene-id>.<aspect>.mp4` exists, use it. This is
   the path for HTML scenes: re-render them with
   `--scene "scenes/<id>/index.html?aspect=9x16" --width 1080 --height 1920`.
   The scene reads `aspect` from `location.search` and lays itself out again.
2. Else crop the master: the largest window of the target aspect, centred on
   `focal_point`, then shifted to hold the union of `critical_regions`.
3. When the union does not fit in that window, the scene is letterboxed and
   the report prints a warning. Re-render that scene (path 1). Never ship a
   blind centre crop that cuts a critical region.

The script prints `outputs`, `warnings`, `frame_counts` and each scene's
`reframe` mode (`crop` with `x`, `y`, `w`, `h`, `fit` or `clip`).

### Formats: `short` and `long`

By `meta.format` in `timeline.json`:

- `short`: every rule above applies. Write `9x16` and `1x1` when the plan
  asks for them.
- `long`: `chapters.txt` comes from `meta.chapters`. Only `16x9` is written:
  a short cut of a long film is a separate `short` production. `cover.jpg`
  is 75% into the last chapter. The last `meta.end_screen_sec` seconds stay
  clear of captions.

Full `long` rules and chapter warnings: `references/ffmpeg-compositing.md`, section 9.

## Self-test and gotchas

`references/self-test-and-gotchas.md`: run its self-tests after a change to a script. Read its gotchas when a render hangs or `xfade` fails.

