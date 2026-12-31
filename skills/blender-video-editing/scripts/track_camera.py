"""Automatic camera solve from footage: detect features at the start and end of the shot, track them
both ways, drop short tracks, solve (keyframes auto-picked), drop high-error tracks, re-solve, and set
up the 3D scene (camera with Camera Solver, footage as background, frame range).

Motion-tracking operators need a Clip Editor, so this runs in a live session with a window (blender-mcp
or the UI); it borrows the largest area as a Clip Editor and restores it. Background mode (-b) returns
an error. Give the real focal length and sensor width when known: the solve is far more stable.
Usage (live/MCP only):
  import track_camera; print(track_camera.run(clip="C:/shots/sh010.mp4", focal=35, sensor=36))
  track_camera.run(clip=..., tripod=True)               # nodal pans: rotation-only solve
  run(clip=None, focal=None, sensor=None, threshold=0.3, min_distance=60, min_frames=10, max_error=2.0,
      tripod=False, setup_scene=True) -> {"solved", "solve_error_px", "tracks", "bundles", "camera", ...}
Read "solved", "solve_error_px" and "warning" (set when the solve failed or the error is above 1 px).
"ok" is true even when the solve failed. Done means solved, below 0.5 px and no warning.
"""
import os
import sys
from dataclasses import dataclass, fields

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402


def _clip_area():
    win = bpy.context.window or (bpy.context.window_manager.windows[0] if bpy.context.window_manager.windows else None)
    if win is None:
        raise RuntimeError("motion tracking needs a window: run in a live session (blender-mcp/UI), not -b")
    area = max(win.screen.areas, key=lambda a: a.width * a.height)
    return win, area


def _solve(ctx, clip):
    with bpy.context.temp_override(**ctx):
        bpy.ops.clip.solve_camera()
    rec = clip.tracking.objects.active.reconstruction
    return rec.is_valid, rec.average_error


@dataclass
class Args:
    clip: str = None
    focal: float = None
    sensor: float = None
    threshold: float = 0.3
    min_distance: int = 60
    min_frames: int = 10
    max_error: float = 2.0
    tripod: bool = False
    setup_scene: bool = True

    @classmethod
    def of(cls, kw):
        names = {f.name for f in fields(cls)}
        return cls(**{k: v for k, v in kw.items() if k in names})


def _arg_error(args):
    background = (RuntimeError("motion tracking operators need a Clip Editor: run in a live session (blender-mcp)")
                  if bpy.app.background else None)
    missing = None if args.clip else ValueError("clip is required")
    return background or missing


def _load(args):
    mc = bpy.data.movieclips.load(bpy.path.abspath(args.clip), check_existing=True)
    sc = bpy.context.scene
    sc.active_clip = mc
    return mc, sc


def _defaults(st):
    st.default_pattern_size, st.default_search_size = 21, 71
    st.default_motion_model, st.use_default_brute, st.use_default_normalization = "Loc", True, True
    st.default_correlation_min = 0.75


def _settings(tr, args):
    if args.sensor:  # sensor first: focal is stored in pixels, so a later sensor change rescales the mm value
        tr.camera.sensor_width = args.sensor
    if args.focal:
        tr.camera.focal_length = args.focal
    st = tr.settings
    _defaults(st)
    st.use_keyframe_selection, st.use_tripod_solver = not args.tripod, args.tripod
    st.refine_intrinsics_focal_length = args.focal is None


def _context(win, area, mc):
    space = area.spaces.active
    space.clip, space.mode = mc, "TRACKING"
    region = next(r for r in area.regions if r.type == "WINDOW")
    return dict(window=win, screen=win.screen, area=area, region=region, space_data=space, edit_movieclip=mc)


def _within(ctx, fn, *a):
    override = bpy.context.temp_override(**ctx)
    with override:
        result = fn(*a)
    return result


def _track_from(sc, args, frame, backwards):
    sc.frame_set(frame)
    bpy.ops.clip.select_all(action="DESELECT")
    bpy.ops.clip.detect_features(threshold=args.threshold, min_distance=args.min_distance, margin=16)
    bpy.ops.clip.track_markers(backwards=backwards, sequence=True)


def _detect(sc, args, frames):
    for frame, backwards in ((frames[0], False), (frames[1], True)):
        _track_from(sc, args, frame, backwards)
    bpy.ops.clip.select_all(action="SELECT")
    bpy.ops.clip.clean_tracks(frames=args.min_frames, error=0.0, action="DELETE_TRACK")


def _drop_worst(max_error):
    bpy.ops.clip.select_all(action="SELECT")
    bpy.ops.clip.clean_tracks(frames=0, error=max_error, action="DELETE_TRACK")


def _refine(ctx, mc, max_error):
    n0 = len(mc.tracking.objects.active.tracks)
    _within(ctx, _drop_worst, max_error)
    removed = n0 - len(mc.tracking.objects.active.tracks)
    ok, err = _solve(ctx, mc)
    return ok, err, removed


def _solve_twice(ctx, mc, max_error):
    ok, err = _solve(ctx, mc)
    if ok and err > max_error * 0.5:
        return _refine(ctx, mc, max_error)
    return ok, err, 0


def _result(mc, frames, solve, tripod):
    return {"ok": True, "clip": mc.name, "frames": list(frames), "solved": solve[0],
            "solve_error_px": round(solve[1], 4),
            "tracks": len(mc.tracking.objects.active.tracks), "removed_high_error": solve[2],
            "bundles": sum(1 for t in mc.tracking.objects.active.tracks if t.has_bundle),
            "focal_mm": round(mc.tracking.camera.focal_length, 3), "tripod": tripod}


def _setup(ctx, sc, frames):
    sc.frame_start, sc.frame_end = frames
    _within(ctx, bpy.ops.clip.setup_tracking_scene)
    return sc.camera.name if sc.camera else None


def _warning(ok, err):
    failed = {"warning": "solve failed: give focal= and sensor=, track more frames, or use tripod=True for pans"}
    high = {"warning": f"solve error {err:.2f} px: > 1 px will slide; refine tracks around the keyframes"}
    return failed if not ok else (high if err > 1.0 else {})


def _finish(res, args, ctx, sc, frames, solve):
    if solve[0] and args.setup_scene:
        res["camera"] = _setup(ctx, sc, frames)
    res.update(_warning(solve[0], solve[1]))
    return res


def _track(args, mc, sc, ctx):
    frames = (mc.frame_start, mc.frame_start + mc.frame_duration - 1)
    _within(ctx, _detect, sc, args, frames)
    solve = _solve_twice(ctx, mc, args.max_error)
    return _finish(_result(mc, frames, solve, args.tripod), args, ctx, sc, frames, solve)


def _prepare(args):
    error = _arg_error(args)
    if error:
        raise error
    mc, sc = _load(args)
    _settings(mc.tracking, args)
    return mc, sc


def run(**kw):
    args = Args.of(kw)
    mc, sc = _prepare(args)
    win, area = _clip_area()
    old = area.ui_type
    area.ui_type = "CLIP_EDITOR"
    try:
        return _track(args, mc, sc, _context(win, area, mc))
    finally:
        area.ui_type = old


if __name__ == "__main__":
    bx.emit({"ok": False, "error": "track_camera needs a live session with a window (import it via blender-mcp)"})
