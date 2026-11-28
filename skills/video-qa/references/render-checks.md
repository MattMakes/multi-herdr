# Render checks

Read this when a check fails or skips.

| # | Check | Fails when |
| :--- | :--- | :--- |
| 1 | `scene_determinism` | Scene `.html/.js/.mjs/.ts` calls `requestAnimationFrame`, `setInterval`, `setTimeout`, `Date.now`, `performance.now` or `Math.random`; HTML CSS has `animation:` or `transition:` other than `none`; a scene folder does not define `window.__seekToFrame` |
| 2 | `render_determinism` | Cold-forward vs warm-reverse probe frame `psnr_avg < 45.0 dB`, fewer than 3 probe frames, or the 2 folders hold different names |
| 3 | `stream_integrity` | No video or audio stream; `r_frame_rate`, `avg_frame_rate` and `meta.fps` differ; `pix_fmt` is not `yuv420p`; size is not `meta.width x meta.height`; a stream duration is more than `0.05 s` from `meta.duration_sec`; `nb_frames` is not `round(duration_sec * fps) +-1` |
| 4 | `frame0_readiness` | Frame 0 `YAVG` outside `[18, 240]` (unless `meta.allow_dark_intro` is `true`), or `YMIN == YMAX` |
| 5 | `hook_motion` | No pair of adjacent `0.5 s` samples in `0.0-3.0 s` has a mean absolute pixel difference `>= 0.03` |
| 6 | `black_frames` | `blackdetect=d=0.05:pic_th=0.98:pix_th=0.03` finds black outside a declared fade; a dark brand background such as `#0B1020` is not black |
| 7 | `freeze_frames` | `freezedetect=n=-60dB:d=1.5` finds a freeze longer than `1.5 s` outside a `static_hold` scene |
| 8 | `audio_loudness` | Integrated loudness is outside `meta.lufs_target` (default `-14.0 LUFS`) `+-1.0 LU`, or true peak is above `-1.0 dBTP` |
| 9 | `audio_boundary_pops` | Audio peak within `20 ms` of a scene cut is above `-3.0 dBFS` |
| 10 | `variants_captions` | A present aspect variant has the wrong size, a duration more than `0.05 s` off, or a frame count different from `master.mp4`; a present caption file does not parse, has an empty cue, overlapping cues, or a cue outside `[0, meta.duration_sec]` |
| 11 | `safe_zone_flash` | A `critical_regions` box leaves `[0, 1]`, crosses the caption zone (`y + h > 0.82`) or, for `9:16`, the right UI zone (`x + w > 0.85`); more than 3 full-frame luminance transitions above `20%` occur in 1 s |
| 12 | `frame_pops` | 1 frame jumps away from its neighbours and the next frame comes back (a pop, or a flash when mean luma changes by more than `20%`) |
| 13 | `cuts_vs_plan` | A hard cut is more than `0.5 s` from every scene boundary (`transition_out` time) |
| 14 | `dead_time` | Little motion for `2.0 s` or longer outside a `static_hold` scene |
| 15 | `flat_opening` | Motion per second in `0-5 s` is under `0.5x` the rest of the film (films of `7 s` or more) |
| 16 | `motion_contrast` | The busiest seconds have under `1.5x` the motion of the calmest (90th vs 10th percentile, films of `6 s` or more) |
| 17 | `loop_seam` | `short` only: `meta.loop` is `true` and the last frame to frame 0 step is above `max(0.02, 3x` the typical step near the ends`)` |
| 18 | `raster_upscale` | A raster image is drawn at `1.2x` its natural size or more; above `1.12x` for `0.5 s` or more is a warning |
| 19 | `cut_flash` | The final 2 frames of a scene differ in mean luma by more than `6%`, except a declared fade hold |
| 20 | `gate_results` | An expected result is missing, has no `pass`/`passed` field, reports failure, or predates its master |
| 21 | `format_fit` | `meta.format` is absent or not `short` or `long`; the master length is outside `15-90 s` (`short`) or `180-900 s` (`long`), `+-0.05 s` |

Variant sizes follow the master's short side `S` and long side `L`:
`16x9.mp4` is `L x S`, `9x16.mp4` is `S x L`, `1x1.mp4` is `S x S`.

Scan scope for check 1: files under `node_modules/`, `vendor/` or `lib/`
folders and `*.min.js` files are vendored libraries and are not scanned.
Comments are not scanned.

Checks 12 to 17 and 19 read every frame in grey at `96 px` on the long side. The measures,
thresholds, gate-result defaults and the `raster-sizes.json` format for check 18 are in
`motion-checks.md`. Without that file check 18
fails when a scene draws an image or video, and skips otherwise.

The gate reads scene bounds from `timeline-master.json` when it exists.
Otherwise, it reads scene bounds from `timeline.json`. Required fields are:

- `meta`: `fps`, `width`, `height`, `duration_sec`, `format` (required);
  `lufs_target`, `aspect`, `allow_dark_intro`, `loop` (optional).
- `scenes[]`: `id`, `start_sec`, `duration_sec` (required);
  `transition_out` (string or `{type, duration_sec}`; a type that contains
  `fade` permits black within `duration_sec` of the cut, default `0.4 s`),
  `static_hold` (`true` permits a freeze inside the scene),
  `critical_regions` (list of normalized `[x, y, w, h]`).

## Probe folders

The probe folders hold the same file names, for frames `0`, `K` and `2K`. The
video-editor renders them with the video-render skill: a cold forward pass to
`probe/forward/` and a warm reverse pass to `probe/reverse/`. Without probe
folders the render determinism check fails when `scenes/` holds HTML.
