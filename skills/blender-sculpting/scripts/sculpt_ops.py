"""Headless-safe sculpt preparation and procedural "sculpt" ops (no Sculpt Mode - it crashes in -b).

Ops run in the order given. An unknown op or symmetrize axis raises ValueError.
  remesh=SIZE        voxel remesh (uniform topology, fuses parts)   e.g. remesh=0.01
                     first applies every modifier, Multires included
  symmetrize=+X      mirror one side onto the other (+X|-X|+Y|-Y|+Z|-Z)
  multires=LEVELS    add Multires if there is none, then subdivide (Catmull-Clark) LEVELS more times
  inflate=DIST       push surface along normals (m); a modifier until apply
  detail=STR,SCALE   noise displacement (organic surface breakup), e.g. detail=0.01,0.05; a modifier until apply
  smooth=ITER        volume-preserving Laplacian smooth; a modifier until apply
  apply              apply all modifiers except Multires
Headless, nothing is kept without --save. The MCP call does not save.
Usage:
  blender -b f.blend -P sculpt_ops.py -- --objects Blob --ops remesh=0.02 symmetrize=+X multires=3 [--save out.blend]
  MCP: import sculpt_ops; print(sculpt_ops.run(objects=["Blob"], ops=["remesh=0.02", "smooth=5"]))
"""
import os
import sys

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

AXES = {"+X": "POSITIVE_X", "-X": "NEGATIVE_X", "+Y": "POSITIVE_Y", "-Y": "NEGATIVE_Y",
        "+Z": "POSITIVE_Z", "-Z": "NEGATIVE_Z"}


def _axis(v):
    known = " ".join(AXES)
    if v not in AXES:
        raise ValueError(f"symmetrize axis {v}: use one of {known}")
    return AXES[v]


def _ctx(ob):
    return bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob],
                                     selected_editable_objects=[ob])


def _apply(ob, keep_multires=True):
    names = [m.name for m in ob.modifiers if not (keep_multires and m.type == "MULTIRES")]
    for name in names:  # names: applied modifiers are freed
        with _ctx(ob):
            bpy.ops.object.modifier_apply(modifier=name)


def _call(ob, operator, **kw):
    override = _ctx(ob)
    with override:
        result = operator(**kw)
    return result


def _remesh(ob, v):
    _apply(ob, keep_multires=False)
    ob.data.remesh_voxel_size = float(v)
    ob.data.use_remesh_preserve_volume = True
    _call(ob, bpy.ops.object.voxel_remesh)


def _symmetrize(ob, v):
    axis = _axis(v or "+X")
    bx.select_only([ob])
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.symmetrize(direction=axis)
    bpy.ops.object.mode_set(mode="OBJECT")


def _multires(ob, v):
    m = next((m for m in ob.modifiers if m.type == "MULTIRES"), None) or ob.modifiers.new("Multires", "MULTIRES")
    for _ in range(int(v)):
        _call(ob, bpy.ops.object.multires_subdivide, modifier=m.name, mode="CATMULL_CLARK")
    m.levels = m.sculpt_levels = m.render_levels = m.total_levels


def _inflate(ob, v):
    d = ob.modifiers.new("Inflate", "DISPLACE")
    d.mid_level, d.strength = 0.0, float(v)


def _detail(ob, v):
    strength, scale = (float(x) for x in v.split(","))
    tex = bpy.data.textures.new(f"{ob.name}_detail", "CLOUDS")
    tex.noise_scale, tex.noise_depth = scale, 4
    d = ob.modifiers.new("Detail", "DISPLACE")
    d.texture, d.strength, d.texture_coords = tex, strength, "LOCAL"


def _smooth(ob, v):
    s = ob.modifiers.new("Smooth", "LAPLACIANSMOOTH")
    s.iterations, s.lambda_factor, s.use_volume_preserve = int(v), 0.5, True


def _apply_op(ob, v):
    _apply(ob)


OPS = {"remesh": _remesh, "symmetrize": _symmetrize, "multires": _multires, "inflate": _inflate,
       "detail": _detail, "smooth": _smooth, "apply": _apply_op}


def _run_op(ob, op):
    k, _, v = op.partition("=")
    if k not in OPS:
        raise ValueError(f"unknown op {op}")
    OPS[k](ob, v)
    return op


def _run_ops(ob, ops):
    log = []
    for op in ops or []:
        log.append(_run_op(ob, op))
    return log


def _report(ob, log):
    bpy.context.view_layer.update()
    mr = next((m for m in ob.modifiers if m.type == "MULTIRES"), None)
    return {"ops": log, "base_faces": len(ob.data.polygons),
            "evaluated_tris": bx.mesh_tris(ob), "multires_levels": mr.total_levels if mr else 0,
            "stack": [m.name for m in ob.modifiers]}


def run(objects=None, ops=None, **_):
    bx.object_mode()
    out = {}
    for ob in bx.objects(objects):
        out[ob.name] = _report(ob, _run_ops(ob, ops))
    return {"ok": True, "objects": out}


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__))
    p.add_argument("--ops", nargs="*", default=[])
    bx.cli(run, p)
