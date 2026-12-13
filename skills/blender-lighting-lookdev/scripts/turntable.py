"""Look-dev scene in one call: framed camera, light rig (studio 3-point / HDRI / both), optional
cyclorama backdrop and a looping turntable (camera + lights orbit; the asset is untouched).

Usage:
  blender -b f.blend -P turntable.py -- --objects Hero [--rig studio|hdri|both] [--hdri path.exr]
      [--hdri-strength 1] [--frames 120] [--lens 85] [--backdrop] [--elevation 15] [--save out.blend]
  MCP: import turntable; print(turntable.run(objects=["Hero"], rig="studio", frames=120))
--rig hdri and --rig both need --hdri. --frames 1 builds a static shot with no animation.
Re-running deletes the objects of the LD_Lookdev collection and unused LD_ materials.
Then render with blender-rendering/render_batch.py (e.g. --frames 1-120 --format MP4).
"""
import math
import os
import sys
from dataclasses import dataclass, field, fields

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

PREFIX = "LD_"
HDRI_RIGS = ("hdri", "both")
STUDIO_RIGS = ("studio", "both")


@dataclass
class Args:
    objects: list = None
    rig: str = "studio"
    hdri: str = None
    hdri_strength: float = 1.0
    frames: int = 120
    lens: float = 85.0
    backdrop: bool = False
    elevation: float = 15.0

    @classmethod
    def of(cls, kw):
        names = {f.name for f in fields(cls)}
        return cls(**{k: v for k, v in kw.items() if k in names})


@dataclass(frozen=True)
class Light:
    name: str
    az: float
    elv: float
    k: float
    size: float


STUDIO = (Light("Key", -45, 35, 1.0, 1.0), Light("Fill", 50, 15, 0.35, 1.5), Light("Rim", 160, 40, 0.8, 0.6))


@dataclass
class Stage:
    sc: object
    col: object
    lo: Vector
    hi: Vector
    center: Vector
    radius: float
    pivot: object = None
    cam: object = None
    dist: float = 0.0
    nlights: int = 0
    rigged: list = field(default_factory=list)


def _bounds(obs):
    bpy.context.view_layer.update()
    pts = [o.matrix_world @ Vector(c) for o in obs for c in o.bound_box]
    lo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    hi = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    return lo, hi


def _drop_data(data):
    stores = (bpy.data.lights, bpy.data.cameras, bpy.data.meshes)
    store = next((s for s in stores if data.name in s and s[data.name] == data), None)
    if store is not None:
        store.remove(data)


def _drop_object(o):
    data = o.data
    bpy.data.objects.remove(o)
    orphan = data is not None and data.users == 0
    if orphan:
        _drop_data(data)


def _clear():
    col = bpy.data.collections.get(PREFIX + "Lookdev")
    doomed = list(col.objects) if col is not None else []
    for o in doomed:
        _drop_object(o)
    unused = [m for m in bpy.data.materials if m.name.startswith(PREFIX) and m.users == 0] if col is not None else []
    for m in unused:
        bpy.data.materials.remove(m)


def _area(name, power, size, loc, target, col, color=(1, 1, 1)):
    ld = bpy.data.lights.new(PREFIX + name, "AREA")
    ld.energy, ld.size, ld.color = power, size, color
    ld.shape = "DISK"
    lo = bpy.data.objects.new(PREFIX + name, ld)
    lo.location = loc
    lo.rotation_euler = (target - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    col.objects.link(lo)
    return lo


def _backdrop(lo, hi, col):
    w = max(hi.x - lo.x, hi.y - lo.y, hi.z - lo.z) * 6
    bm = bmesh.new()
    a = bm.verts.new((-w / 2, -w / 2, 0))
    b = bm.verts.new((w / 2, -w / 2, 0))
    c = bm.verts.new((w / 2, w / 2, 0))
    d = bm.verts.new((-w / 2, w / 2, 0))
    e = bm.verts.new((w / 2, w / 2, w * 0.6))
    f = bm.verts.new((-w / 2, w / 2, w * 0.6))
    bm.faces.new((a, b, c, d))
    bm.faces.new((d, c, e, f))
    me = bpy.data.meshes.new(PREFIX + "Backdrop")
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(PREFIX + "Backdrop", me)
    ob.location = (((lo.x + hi.x) / 2), ((lo.y + hi.y) / 2), lo.z)
    bev = ob.modifiers.new("Curve", "BEVEL")
    bev.width, bev.segments, bev.limit_method = w * 0.25, 16, "ANGLE"
    for p in me.polygons:
        p.use_smooth = True
    mat = bpy.data.materials.new(PREFIX + "Backdrop")
    bsdf = bx.node(mat.node_tree, "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = (0.18, 0.18, 0.18, 1)  # 18% grey
    bsdf.inputs["Roughness"].default_value = 0.8
    me.materials.append(mat)
    col.objects.link(ob)
    return ob


def _collection(sc):
    col = bpy.data.collections.get(PREFIX + "Lookdev") or bpy.data.collections.new(PREFIX + "Lookdev")
    linked = col.name in sc.collection.children
    if not linked:
        sc.collection.children.link(col)
    return col


def _stage(args):
    _check_rig(args)
    bx.object_mode()
    obs = bx.objects(args.objects, types=("MESH", "CURVE", "FONT", "CURVES", "ARMATURE"))
    _clear()
    sc = bpy.context.scene
    col = _collection(sc)
    st = Stage(sc=sc, col=col, **_framing(obs))
    st.pivot = _pivot(st)
    return st


def _framing(obs):
    lo, hi = _bounds(obs)
    return {"lo": lo, "hi": hi, "center": (lo + hi) / 2, "radius": max((hi - lo).length / 2, 1e-3)}


def _pivot(st):
    pivot = bpy.data.objects.new(PREFIX + "Pivot", None)
    pivot.location = st.center
    st.col.objects.link(pivot)
    return pivot


def _fov(sensor_width, lens, sc):
    fov = 2 * math.atan(sensor_width / (2 * lens))  # horizontal (sensor_fit AUTO, landscape)
    aspect = sc.render.resolution_x / sc.render.resolution_y
    return min(fov, 2 * math.atan(math.tan(fov / 2) / aspect)) if aspect >= 1 else fov * aspect


def _place_camera(cam, st, elevation):
    el = math.radians(elevation)
    cam.location = st.center + Vector((0, -math.cos(el), math.sin(el))) * st.dist
    cam.rotation_euler = (st.center - cam.location).to_track_quat("-Z", "Y").to_euler()


def _camera_data(st, lens):
    cam_d = bpy.data.cameras.new(PREFIX + "Cam")
    cam_d.lens = lens
    st.dist = st.radius / math.sin(_fov(cam_d.sensor_width, lens, st.sc) / 2) * 1.1  # fits the bounding sphere on the narrower axis
    cam_d.clip_start, cam_d.clip_end = st.dist / 100, st.dist * 20
    return cam_d


def _camera(st, args):
    cam = bpy.data.objects.new(PREFIX + "Cam", _camera_data(st, args.lens))
    _place_camera(cam, st, args.elevation)
    st.col.objects.link(cam)
    st.sc.camera = cam
    st.cam = cam
    st.rigged.append(cam)


def _direction(az, elv):
    a, e = math.radians(az), math.radians(elv)
    return Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))


def _studio_light(st, lt, d):
    loc = st.center + _direction(lt.az, lt.elv) * d
    return _area(lt.name, 60 * d * d * lt.k, st.radius * lt.size, loc, st.center, st.col)


def _studio(st, rig):
    d = st.dist * 0.8
    specs = STUDIO if rig in STUDIO_RIGS else ()
    for lt in specs:
        st.rigged.append(_studio_light(st, lt, d))
    st.nlights += len(specs)


def _hdri_world(wt, bg, args):
    env = next((n for n in wt.nodes if n.type == "TEX_ENVIRONMENT"), None) or wt.nodes.new("ShaderNodeTexEnvironment")
    env.image = bpy.data.images.load(bpy.path.abspath(args.hdri), check_existing=True)
    wt.links.new(env.outputs["Color"], bg.inputs["Color"])
    bg.inputs["Strength"].default_value = args.hdri_strength
    return 1


def _flat_world(wt, bg, args):
    for l in list(bg.inputs["Color"].links):
        wt.links.remove(l)
    bg.inputs["Color"].default_value = (0.05, 0.05, 0.05, 1)
    bg.inputs["Strength"].default_value = 0.5
    return 0


def _world(st, args):
    world = st.sc.world or bpy.data.worlds.new("World")
    st.sc.world = world
    wt = world.node_tree
    bg = bx.node(wt, "BACKGROUND")
    out_n = bx.node(wt, "OUTPUT_WORLD")
    fill = _hdri_world if args.rig in HDRI_RIGS else _flat_world
    st.nlights += fill(wt, bg, args)
    _link_output(wt, bg, out_n)


def _link_output(wt, bg, out_n):
    surface = out_n.inputs["Surface"] if out_n else None
    unlinked = surface is not None and not surface.is_linked
    if unlinked:
        wt.links.new(bg.outputs["Background"], surface)


def _attach(o, pivot):
    o.parent = pivot
    o.matrix_parent_inverse = pivot.matrix_world.inverted()


def _attach_all(st, args):
    st.rigged += [_backdrop(st.lo, st.hi, st.col)] if args.backdrop else []
    bpy.context.view_layer.update()  # pivot matrix must be evaluated before parenting
    for o in st.rigged:  # camera, lights and backdrop orbit together; the asset stays untouched
        _attach(o, st.pivot)


def _animate(sc, pivot, frames):
    sc.frame_start, sc.frame_end = 1, frames
    pivot.rotation_euler = (0, 0, 0)
    pivot.keyframe_insert("rotation_euler", index=2, frame=1)
    pivot.rotation_euler = (0, 0, 2 * math.pi)  # full turn lands on frame N+1
    pivot.keyframe_insert("rotation_euler", index=2, frame=frames + 1)
    keys = [kp for fc in _fcurves(pivot) for kp in fc.keyframe_points]
    for kp in keys:
        kp.interpolation = "LINEAR"


def _result(st, args):
    return {"ok": True, "camera": st.cam.name, "lens": args.lens, "distance": round(st.dist, 3), "lights": st.nlights,
            "frames": args.frames, "pivot": st.pivot.name, "collection": st.col.name,
            "note": "frame N+1 == frame 1, so 1..N loops seamlessly"}


def _check_rig(args):
    no_hdri = args.rig in HDRI_RIGS and not args.hdri
    message = f"--rig {args.rig} needs --hdri <path to .exr or .hdr>"
    if no_hdri:
        raise ValueError(message)


def run(**kw):
    args = Args.of(kw)
    st = _stage(args)
    _camera(st, args)
    _studio(st, args.rig)
    _world(st, args)
    _attach_all(st, args)
    animated = args.frames and args.frames > 1
    if animated:
        _animate(st.sc, st.pivot, args.frames)
    return _result(st, args)


def _fcurves(ob):
    from bpy_extras import anim_utils
    ad = ob.animation_data
    cb = anim_utils.action_get_channelbag_for_slot(ad.action, ad.action_slot)
    return list(cb.fcurves) if cb else []


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__))
    p.add_argument("--rig", default="studio", choices=["studio", "hdri", "both"])
    p.add_argument("--hdri", default=None)
    p.add_argument("--hdri-strength", type=float, default=1.0)
    p.add_argument("--frames", type=int, default=120)
    p.add_argument("--lens", type=float, default=85.0)
    p.add_argument("--backdrop", action="store_true")
    p.add_argument("--elevation", type=float, default=15.0)
    bx.cli(run, p)
