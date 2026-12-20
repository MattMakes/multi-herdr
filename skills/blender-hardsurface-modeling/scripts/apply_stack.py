"""Build (and optionally apply) a production hard-surface modifier stack.

Presets:
  midpoly : booleans -> Bevel(angle, harden normals) -> Weighted Normal(keep sharp)  [games]
  subd    : booleans -> Bevel(1 seg, support edge) -> Subdivision(2) + Smooth by Angle  [renders]
  render  : booleans -> Bevel(4 seg, arc miter) -> Weighted Normal                      [renders]
--mirror X [Y Z] puts a Mirror (clip + merge) first, before the booleans.
Bevel width defaults to 1% of the object's largest dimension (override with --width, metres).
Usage:
  blender -b f.blend -P apply_stack.py -- --objects Body [--preset midpoly] [--mirror X] [--width 0.01]
      [--segments 3] [--angle 30] [--cutters CutA CutB] [--solver EXACT|MANIFOLD|FLOAT]
      [--triangulate] [--apply] [--save out.blend]
  MCP: import apply_stack; print(apply_stack.run(objects=["Body"], cutters=["Hole"]))
"""
import math
import os
import sys
from dataclasses import dataclass, fields

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

PREFIX = "HS_"  # our modifiers; re-running replaces them


def _smooth_faces(me):
    a = me.attributes.get("sharp_face")
    if a:
        me.attributes.remove(a)


def _mirror(ob, axes):
    if not axes:
        return
    m = ob.modifiers.new(f"{PREFIX}Mirror", "MIRROR")
    m.use_axis = [a in axes for a in "XYZ"]
    m.use_clip = m.use_mirror_merge = True


@dataclass
class Args:
    objects: list = None
    preset: str = "midpoly"
    width: float = None
    segments: int = None
    angle: float = 30.0
    cutters: list = None
    solver: str = "EXACT"
    operation: str = "DIFFERENCE"
    triangulate: bool = False
    apply: bool = False
    mirror: list = None

    @classmethod
    def of(cls, kw):
        names = {f.name for f in fields(cls)}
        return cls(**{k: v for k, v in kw.items() if k in names})


def _call(ob, operator, **kw):
    override = bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob],
                                         selected_editable_objects=[ob])
    with override:
        result = operator(**kw)
    return result


def _hide_cutter(c):
    c.display_type = "WIRE"
    c.hide_render = True
    c.visible_shadow = False


def _cutters(args):
    cut_obs = [bpy.data.objects[n] for n in args.cutters or []]
    for c in cut_obs:
        _hide_cutter(c)
    return cut_obs


def _reset(ob):
    ours = [m for m in ob.modifiers if m.name.startswith(PREFIX)]
    for m in ours:
        ob.modifiers.remove(m)
    _smooth_faces(ob.data)  # harden normals / weighted normals need smooth shading


def _width(ob, args):
    return args.width or max(ob.dimensions) * 0.01 / max(max(ob.scale), 1e-6)


def _boolean(ob, c, args):
    b = ob.modifiers.new(f"{PREFIX}Bool_{c.name}", "BOOLEAN")
    b.object, b.operation = c, args.operation
    bx.set_enum(b, "solver", args.solver)


def _bevel(ob, w, angle):
    bev = ob.modifiers.new(f"{PREFIX}Bevel", "BEVEL")
    bev.width = w
    bev.limit_method = "ANGLE"
    bev.angle_limit = math.radians(angle)
    bev.use_clamp_overlap = True
    bev.miter_outer = "MITER_ARC"
    return bev


def _subd(ob, bev, args):
    bev.segments = args.segments or 1
    sub = ob.modifiers.new(f"{PREFIX}Subd", "SUBSURF")
    sub.levels, sub.render_levels = 2, 2
    _call(ob, bpy.ops.object.shade_auto_smooth, angle=math.radians(args.angle))
    sba = ob.modifiers[-1]
    sba.name = f"{PREFIX}SmoothByAngle"


def _weighted(ob, bev, args):
    bev.segments = args.segments or (3 if args.preset == "midpoly" else 4)
    bev.profile = 0.5
    bev.harden_normals = True
    wn = ob.modifiers.new(f"{PREFIX}WeightedNormal", "WEIGHTED_NORMAL")
    wn.mode, wn.weight, wn.keep_sharp = "FACE_AREA", 50, True


def _triangulate(ob):
    t = ob.modifiers.new(f"{PREFIX}Triangulate", "TRIANGULATE")
    t.keep_custom_normals = True
    t.quad_method, t.ngon_method = "BEAUTY", "BEAUTY"


def _stack(ob, cut_obs, args, w):
    _mirror(ob, args.mirror)
    for c in cut_obs:
        _boolean(ob, c, args)
    bev = _bevel(ob, w, args.angle)
    finish = _subd if args.preset == "subd" else _weighted
    finish(ob, bev, args)
    if args.triangulate:
        _triangulate(ob)


def _apply_one(ob, name):
    res = _call(ob, bpy.ops.object.modifier_apply, modifier=name)
    return name if res == {"FINISHED"} else f"FAILED:{name}"


def _apply(ob):
    # names first: a modifier struct is freed once applied (reading it after = garbage/crash)
    names = [m.name for m in ob.modifiers if m.name.startswith(PREFIX)]
    applied = []
    for name in names:
        applied.append(_apply_one(ob, name))
    return applied


def _object(ob, cut_obs, args):
    _reset(ob)
    w = _width(ob, args)
    _stack(ob, cut_obs, args, w)
    before = bx.mesh_tris(ob, evaluated=False)
    after = bx.mesh_tris(ob)
    applied = _apply(ob) if args.apply else []
    return {"bevel_width": round(w, 5), "tris_base": before, "tris_final": after,
            "stack": [m.name for m in ob.modifiers], "applied": applied}


def run(**kw):
    args = Args.of(kw)
    bx.object_mode()
    obs = bx.objects(args.objects)
    cut_obs = _cutters(args)
    targets = [ob for ob in obs if ob not in cut_obs]
    report = {}
    for ob in targets:
        report[ob.name] = _object(ob, cut_obs, args)
    return {"ok": True, "preset": args.preset, "objects": report}


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__))
    p.add_argument("--preset", default="midpoly", choices=["midpoly", "subd", "render"])
    p.add_argument("--width", type=float, default=None)
    p.add_argument("--segments", type=int, default=None)
    p.add_argument("--angle", type=float, default=30.0)
    p.add_argument("--cutters", nargs="*", default=None)
    p.add_argument("--mirror", nargs="*", default=None, choices=["X", "Y", "Z"])
    p.add_argument("--solver", default="EXACT", choices=["EXACT", "MANIFOLD", "FLOAT"])
    p.add_argument("--operation", default="DIFFERENCE", choices=["DIFFERENCE", "UNION", "INTERSECT"])
    p.add_argument("--triangulate", action="store_true")
    p.add_argument("--apply", action="store_true")
    bx.cli(run, p)
