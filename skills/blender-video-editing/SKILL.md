---
name: blender-video-editing
description: Video in Blender 5.2 - Video Sequencer edits from Python (clips, image sequences, crossfades, titles, music fades, proxies, color management, H.264/AAC output) and motion tracking (feature detection, camera solve, scene orientation, tripod and plane tracking, stabilization) for VFX shots. Use to cut renders/footage together or match-move a camera.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Video editing and tracking

Goal: cut clips into one video file that is proven to decode with the right frame count and size, or solve a camera from footage with an error low enough that 3D objects do not slide against the plate.

The full execution model is in `blender-core`. Rendering the 3D shots and the compositor (5.0 API) are in `blender-rendering`. The minimum to run this skill:
- **Headless** (`-b`: Blender with no window, started from a shell): `blender -b [file.blend] -P <skills_dir>/blender-video-editing/scripts/vse_edit.py -- <flags>`. The result is the one printed line `@@JSON@@{...}`.
- **Live session** (a running Blender with a window, reached through the blender-mcp server): first `import sys; sys.path.insert(0, r"<skills_dir>/blender-video-editing/scripts")`, then import the script and call `run(...)`, which returns the same result as a dict.
- `//` at the start of a path means "relative to the open .blend". With no .blend open there is no such folder: open one (`blender -b shot.blend -P ...`) or pass absolute paths.
- "The user" below is whoever gave you the task. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

## One call each
```
blender -b shot.blend -P scripts/vse_edit.py -- --clips //renders/sh010/ //renders/sh020/ //logo.png --crossfade 12 --title "Project" --audio //music.wav --out //edit.mp4 --render
blender -b shot.blend -P scripts/vse_edit.py -- --clips a.mp4 b.mp4 c.mp4 --crossfade 0 --fps 24 --out //review/f_#### --render   # hard cuts to PNG
```
```python
import track_camera; print(track_camera.run(clip="C:/shots/sh010.mp4", focal=35, sensor=36))  # live session only
```

## vse_edit.py
A good edit: the shots in the asked order, at the footage frame rate, colors untouched, in a file that decodes. The script does a straight assembly: clips in the given order, one crossfade length for every cut, one title, no trims. Order, crossfade length, title and music are the editor's choices, passed as arguments: take them from the task, and decide what it leaves open (the script defaults are starting points, not rules). For more than that (a trim, a different transition per cut, a grade), edit the strips in the `Edit` scene afterwards. A re-run of the script replaces that hand work.
- **Match the frame rate first.** Find the footage rate (the render settings that made the shots, or a media probe of the file) and pass it as `--fps` (default 30). Mixed rates drift audio: when one clip differs, re-render it or retime it (`SPEED` effect) before the edit.
- Builds into its own `Edit` scene (`--scene`), so 3D scenes stay untouched. Clips go on alternating channels 1/2, crossfades (`CROSS`) on 3, the title on 4, clip audio on 6/7 (movies get their sound strip), and music on 8 (trimmed to the edit with a `--audio-fade` volume fade-out).
- A clip may be a movie, a still (`--still-seconds`), a folder of frames, or a `####` pattern. Each crossfade overlaps the previous clip by `--crossfade` frames, so the edit gets shorter by that much per cut. Re-running replaces the previous edit.
- Sets **view transform Standard**: footage must pass through untouched (measured: AgX turned pure red into 0.86/0.23/0.13). Grade on purpose with strip modifiers instead.
- Output: `.mp4/.mov/.mkv` = H.264 (CRF high, preset good) + AAC 192k stereo. Any other path = PNG frames. 5.0+ needs `image_settings.media_type = "VIDEO"` **before** `file_format = "FFMPEG"`. After a video render it decodes the file back and reports `bytes`, `decoded` (frame count, size) and `decode_ok`.
- **Done when**, for video: `ok` and `decode_ok` are true, which means `decoded.frames` equals `frame_end` and `decoded.size` equals `--resolution`. For PNG output `ok` proves nothing, because the script does not check the frames: count the PNG files in the output folder yourself, and the count must equal `frame_end`.

## By hand, outside the script
`vse_edit.py` does not build proxies or set per-strip color. The names below are for Blender 5.2. On another version, confirm that a property or operator exists before you use it (`dir(strip)`, `strip.bl_rna.properties`, `dir(bpy.ops.sequencer)`) and keep the goal: footage unchanged, output verified by decoding it back.
- Heavy footage: build proxies (`strip.use_proxy = True`, `strip.proxy.build_25 = True`, then `sequencer.rebuild_proxy`). 5.2 builds only proxies (no `.blen_tc` timecode files anymore). `rebuild_proxy` needs a Sequencer editor, so it fails its poll in `-b`: build proxies only in a live session. Proxies only speed up playback in the UI, so a headless render does not need them.
- Per-strip color: `strip.colorspace_settings.name` (sRGB for 8-bit video, Linear Rec.709 for EXR renders). A dedicated edit scene keeps 3D color settings out of the edit.
- Strip edits: timing is `left_handle`/`right_handle`/`duration` (the names since 5.1). Strip keyframes live on the **scene's** action. `strips.new_movie(..., stream=N)` / `new_sound(stream=N)` pick a stream from a multi-track file (5.2).

## Motion tracking (track_camera.py, live session)
- The Clip Editor operators need a window, so this borrows the largest area, runs, and restores it. In `-b` it raises. It detects features at the first and last frame, tracks both ways, deletes tracks shorter than `min_frames`, solves (auto keyframes, refines focal only if unknown), deletes tracks above `max_error` px and re-solves, then runs `setup_tracking_scene` (camera + Camera Solver constraint, background footage, frame range).
- **Done when**: `solved` is true, `solve_error_px` is below 0.5, the result has no `warning` key, and `camera` names the new camera. Do not go by `ok`: it is true even when the solve failed.
- Quality bar: < 0.3 px great, < 0.5 good, > 1 px slides. From 0.5 to 1 px the script gives no warning, but it is not done: work through "When it does not work", and if the error stays there, report it as a borderline solve with the number. Reference, measured on a synthetic 40-frame dolly at 960×540: 56 tracks, **0.19 px** solve error, 35 mm focal kept exactly.
- Give `focal`/`sensor` whenever known. The solver is far more stable than when refining the focal. Set the sensor before the focal (focal is stored in px).
- Nodal pans (camera only rotates): `tripod=True`. A normal solve fails without parallax.
- Orient the scene after solving: select 3 floor tracks → `clip.set_plane(plane="FLOOR")`, 1 track → `clip.set_origin()`, 2 tracks a known distance apart → `clip.set_scale(distance=…)`. Otherwise scale and up are arbitrary. `track_camera.py` does not orient. Which tracks lie on the floor is read from the picture, which Python does not show you: ask the user to name them, or to run the 3 operators in the Clip Editor. With nobody to ask, leave the scene unoriented and say so in your result. Select a track with `track.select = True`. The operators need a Clip Editor context. Reuse the one the script builds, and restore the area after:
  ```python
  import bpy, track_camera as tc
  win, area = tc._clip_area(); old = area.ui_type; area.ui_type = "CLIP_EDITOR"
  try:
      with bpy.context.temp_override(**tc._context(win, area, bpy.context.scene.active_clip)):
          bpy.ops.clip.set_plane(plane="FLOOR")
  finally:
      area.ui_type = old
  ```
  Check: the solved camera sits above the floor plane, and the distance between the 2 scale tracks in the scene equals the distance you passed.
- Other jobs, not scripted (live session, same Clip Editor context): screen/sign replacement → `clip.create_plane_track()` on 4+ tracks of a planar surface. Shaky footage → 2D stabilization (`tracking.stabilization.use_2d_stabilization`, add tracks). Points for modeling → `clip.bundles_to_mesh()`. These are pointers only, with no order, inputs or check: confirm each name on your version (`dir(bpy.ops.clip)`) and prove the result with a render.

## When it does not work
- Only a headless Blender, no live session: tracking is not available. Report that it needs a live session and stop the tracking part. The edit half still runs headless.
- Solve failed, or error 0.5 px or above. Try in this order, one re-run each: give `focal=` and `sensor=`; track more frames; `tripod=True` if the camera only pans; then lower `max_error` (default 2.0) or raise `min_frames` (default 10). After 3 re-runs without a pass, stop and report the best `solve_error_px` as it is, not as done. The footage tips below say what a reshoot must change.
- `decode_ok` is false: compare `decoded.frames` with `frame_end` and `decoded.size` with `--resolution`, and report which one differs. Render once more. If it fails again, report it as failed.
- Black or empty render: see Gotchas.

## Shooting/footage tips that make solves work
Fast shutter (little motion blur), real parallax (move the camera, don't just pan), textured static surfaces at several depths, no rolling-shutter whip pans, and a lens grid shot to calibrate distortion when using wide lenses.

## Gotchas
- `bpy.ops.render.render(animation=True)` renders the sequencer only when `scene.render.use_sequencer` is on and the strips are in the **scene being rendered**. The script renders its own edit scene.
- Removing a clip also removes its effect strips. Collect names before deleting in loops.
- Image sequences must be contiguous. Missing frames show as black.
