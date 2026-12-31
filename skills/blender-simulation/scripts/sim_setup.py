"""Set up and bake simulations: rigid bodies, classic cloth (presets), 5.2 node-based cloth
(experimental Cloth Dynamics asset + Collider assets), then bake / bake-to-keyframes.

Usage:
  blender -b f.blend -P sim_setup.py -- --rigid --active Crate1 Crate2 --passive Floor [--shape CONVEX_HULL]
      [--density 500] [--frames 1 120] [--bake] [--to-keys] [--save out.blend]
  blender -b f.blend -P sim_setup.py -- --cloth Flag --preset cotton --pin PinGroup --colliders Pole [--bake]
  blender -b f.blend -P sim_setup.py -- --gn-cloth Sheet --colliders Table --set Bendiness=0.5 [--bake]
  MCP: import sim_setup as s; print(s.run(rigid=True, active=["Crate"], passive=["Floor"], bake=True))
Returns per-object settings and, after baking, the final world positions / evaluated bounds.
--rigid uses only the objects named by --active and --passive. --to-keys needs --rigid and --bake.
"""
import os
import sys
from dataclasses import dataclass, fields

import bmesh
import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

CLOTH = {  # Blender's built-in presets (scripts/presets/cloth)
    "cotton": dict(quality=5, mass=0.3, tension_stiffness=15, compression_stiffness=15, shear_stiffness=15,
                   bending_stiffness=0.5, tension_damping=5, air_damping=1),
    "denim": dict(quality=12, mass=1, tension_stiffness=40, compression_stiffness=40, shear_stiffness=40,
                  bending_stiffness=10, tension_damping=25, air_damping=1),
    "leather": dict(quality=15, mass=0.4, tension_stiffness=80, compression_stiffness=80, shear_stiffness=80,
                    bending_stiffness=150, tension_damping=25, air_damping=1),
    "rubber": dict(quality=7, mass=3, tension_stiffness=15, compression_stiffness=15, shear_stiffness=15,
                   bending_stiffness=25, tension_damping=25, air_damping=1),
    "silk": dict(quality=5, mass=0.15, tension_stiffness=5, compression_stiffness=5, shear_stiffness=5,
                 bending_stiffness=0.05, tension_damping=0, air_damping=1),
}
DYN_BLEND = "geometry_nodes_dynamics_assets.blend"


def _ctx(ob):
    return bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob],
                                     selected_editable_objects=[ob])


def _volume(ob):
    bm = bmesh.new()
    bm.from_object(ob, bpy.context.evaluated_depsgraph_get())
    bm.transform(ob.matrix_world)
    v = abs(bm.calc_volume(signed=False))
    bm.free()
    return v


def _asset_group(name_prefix):
    ng = next((g for g in bpy.data.node_groups if g.name.startswith(name_prefix)), None)
    if ng:
        return ng
    path = os.path.join(bpy.utils.system_resource("DATAFILES"), "assets", "nodes", DYN_BLEND)
    with bpy.data.libraries.load(path, link=False) as (src, dst):
        dst.node_groups = [n for n in src.node_groups if n.startswith(name_prefix)][:1]
    if not dst.node_groups:
        raise RuntimeError(f"asset '{name_prefix}' not found in {DYN_BLEND} (needs Blender 5.2+)")
    return dst.node_groups[0]


def _set_inputs(mod, values):
    items = {i.name: i.identifier for i in mod.node_group.interface.items_tree if getattr(i, "in_out", "") == "INPUT"}
    for k, v in values.items():
        it = getattr(mod.properties.inputs, items[k])
        if isinstance(v, str) and v.startswith("@"):
            it.type, it.attribute_name = "ATTRIBUTE", v[1:]
        else:
            it.value = v


def _num(s):
    try:
        return int(s)
    except ValueError:
        try:
            return float(s)
        except ValueError:
            return {"true": True, "false": False}.get(s.lower(), s)


@dataclass
class Args:
    rigid: bool = False
    active: list = None
    passive: list = None
    shape: str = "CONVEX_HULL"
    density: float = 500.0
    friction: float = 0.5
    bounce: float = 0.1
    cloth: str = None
    preset: str = "cotton"
    pin: str = None
    colliders: list = None
    gn_cloth: str = None
    set: list = None
    frames: list = None
    bake: bool = False
    to_keys: bool = False

    @classmethod
    def of(cls, kw):
        names = {f.name for f in fields(cls)}
        return cls(**{k: v for k, v in kw.items() if k in names})


def _arg_error(a):
    rigid_error = ("--rigid needs --active or --passive object names"
                   if a.rigid and not (a.active or a.passive) else None)
    keys_error = "--to-keys needs --rigid and --bake" if a.to_keys and not (a.rigid and a.bake) else None
    return rigid_error or keys_error


def _call(ob, operator, **kw):
    override = _ctx(ob)
    with override:
        result = operator(**kw)
    return result


def _scene_call(sc, operator):
    override = bpy.context.temp_override(scene=sc)
    with override:
        result = operator()
    return result


def _world(sc):
    if sc.rigidbody_world is None:
        _scene_call(sc, bpy.ops.rigidbody.world_add)
    rbw = sc.rigidbody_world
    if rbw.collection is None:
        rbw.collection = bpy.data.collections.new("RigidBodyWorld")
    rbw.point_cache.frame_start, rbw.point_cache.frame_end = sc.frame_start, sc.frame_end
    rbw.substeps_per_frame, rbw.solver_iterations = 10, 10
    return rbw


def _rigid_targets(a):
    return [(kind, ob) for kind, names in (("ACTIVE", a.active), ("PASSIVE", a.passive))
            for ob in (bx.objects(names) if names else [])]


def _shape(ob, kind, a):
    mesh_hull = kind == "PASSIVE" and a.shape == "CONVEX_HULL" and len(ob.data.polygons) > 6
    return "MESH" if mesh_hull else a.shape


def _contact(rb, a):
    rb.friction, rb.restitution = a.friction, a.bounce
    rb.use_margin, rb.collision_margin = True, 0.001


def _rigid_body(ob, kind, a):
    if ob.rigid_body is None:
        _call(ob, bpy.ops.rigidbody.object_add, type=kind)
    rb = ob.rigid_body
    rb.type = kind
    rb.collision_shape = _shape(ob, kind, a)
    _contact(rb, a)
    if kind == "ACTIVE":
        rb.mass = max(_volume(ob) * a.density, 0.01)
    return {"type": kind, "shape": rb.collision_shape, "mass": round(rb.mass, 3)}


def _rigid(sc, a):
    _world(sc)
    rec = {}
    for kind, ob in _rigid_targets(a):
        rec[ob.name] = _rigid_body(ob, kind, a)
    return rec


def _cloth_mod(ob):
    return next((m for m in ob.modifiers if m.type == "CLOTH"), None) or ob.modifiers.new("Cloth", "CLOTH")


def _collide(m):
    m.collision_settings.use_collision = True
    m.collision_settings.use_self_collision = True
    m.collision_settings.distance_min = 0.005


def _cloth(sc, a):
    ob = bpy.data.objects[a.cloth]
    m = _cloth_mod(ob)
    for k, v in CLOTH[a.preset].items():
        setattr(m.settings, k, v)
    _collide(m)
    if a.pin:
        m.settings.vertex_group_mass = a.pin
    m.point_cache.frame_start, m.point_cache.frame_end = sc.frame_start, sc.frame_end
    return {"object": ob.name, "preset": a.preset, "pin": a.pin}


def _effectors(sc):
    col = bpy.data.collections.get("Effectors") or bpy.data.collections.new("Effectors")
    if col.name not in sc.collection.children:
        sc.collection.children.link(col)
    return col


def _gn_mod(ob, ng):
    return next((m for m in ob.modifiers if m.type == "NODES" and m.node_group == ng), None) \
        or ob.modifiers.new("Cloth Dynamics", "NODES")


def _gn_values(a):
    vals = {k: _num(v) for k, v in (kv.split("=", 1) for kv in a.set or [])}
    if a.pin:
        vals["Pin Group"] = f"@{a.pin}"
    return vals


def _gn_cloth(sc, a):
    ob = bpy.data.objects[a.gn_cloth]
    ng = _asset_group("Cloth Dynamics")
    mod = _gn_mod(ob, ng)
    mod.node_group = ng
    vals = _gn_values(a)
    if a.colliders:
        vals["Effectors Collection"] = _effectors(sc)
    _set_inputs(mod, vals)
    return {"object": ob.name, "group": ng.name, "inputs": {k: str(v) for k, v in vals.items()}}


def _gn_collider(c, cg):
    has_mod = any(m.type == "NODES" and m.node_group == cg for m in c.modifiers)
    if not has_mod:
        c.modifiers.new("Collider", "NODES").node_group = cg
    col = bpy.data.collections["Effectors"]
    linked = c.name in col.objects
    if not linked:
        col.objects.link(c)


def _collider(c, cg, a):
    gn = a.gn_cloth
    if gn:
        _gn_collider(c, cg)
    classic = a.cloth or not gn
    needs = classic and not any(m.type == "COLLISION" for m in c.modifiers)
    if needs:
        c.modifiers.new("Collision", "COLLISION")


def _colliders(sc, a):
    cg = _asset_group("Collider") if a.gn_cloth else None
    for c in bx.objects(a.colliders):
        _collider(c, cg, a)
    return a.colliders


def _pose(sc, f, keyed):
    sc.frame_set(f)
    return [(f, o.matrix_world.copy()) for o in keyed]


def _step(sc, keyed):
    poses = []
    for f in range(sc.frame_start, sc.frame_end + 1):
        poses.append(_pose(sc, f, keyed))
    return {o: [p[i] for p in poses] for i, o in enumerate(keyed)}


def _key(o, f, m):
    o.matrix_world = m
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_quaternion", frame=f)


def _keyframe(o, samples):
    _call(o, bpy.ops.rigidbody.object_remove)
    o.rotation_mode = "QUATERNION"
    for f, m in samples:
        _key(o, f, m)


def _bake_keys(mats):
    names = [o.name for o in mats]
    for o, samples in mats.items():
        _keyframe(o, samples)
    return names


def _final(n):
    ob = bpy.data.objects[n]
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    zs = [(ev.matrix_world @ v.co).z for v in ev.data.vertices] if ev.type == "MESH" else [0]
    return {"loc": bx.r(tuple(ev.matrix_world.translation), 3), "min_z": round(min(zs), 3)}


def _keyed(a, out):
    return [bpy.data.objects[n] for n, r in out.get("rigid", {}).items() if r["type"] == "ACTIVE"] \
        if a.rigid and a.to_keys else []


def _bake(sc, a, out):
    keyed = _keyed(a, out)
    mats = _step(sc, keyed)
    # rigidbody.bake_to_keyframes needs a UI context; do it by hand
    baked = {"baked_to_keyframes": _bake_keys(mats)} if keyed else {}
    names = list(out.get("rigid", {})) + [x for x in (a.cloth, a.gn_cloth) if x]
    return {**baked, "final_frame": sc.frame_end, "result": {n: _final(n) for n in names}}


def _prepare(a):
    error = _arg_error(a)
    if error:
        raise ValueError(error)
    bx.object_mode()
    sc = bpy.context.scene
    if a.frames:
        sc.frame_start, sc.frame_end = a.frames
    return sc


STEPS = {"rigid": _rigid, "cloth": _cloth, "gn_cloth": _gn_cloth, "colliders": _colliders}


def run(**kw):
    a = Args.of(kw)
    sc = _prepare(a)
    out = {"ok": True}
    chosen = [(key, step) for key, step in STEPS.items() if getattr(a, key)]
    for key, step in chosen:
        out[key] = step(sc, a)
    if a.bake:
        out.update(_bake(sc, a, out))
    return out


if __name__ == "__main__":
    p = bx.parser(__doc__)
    p.add_argument("--rigid", action="store_true")
    p.add_argument("--active", nargs="*", default=None)
    p.add_argument("--passive", nargs="*", default=None)
    p.add_argument("--shape", default="CONVEX_HULL", choices=["CONVEX_HULL", "MESH", "BOX", "SPHERE", "CAPSULE",
                                                             "CYLINDER", "CONE", "COMPOUND"],
                   help="for every named object; default: a passive object of more than 6 faces becomes MESH")
    p.add_argument("--density", type=float, default=500.0, help="kg/m3 (wood 500, concrete 2400, steel 7850)")
    p.add_argument("--friction", type=float, default=0.5)
    p.add_argument("--bounce", type=float, default=0.1)
    p.add_argument("--cloth", default=None)
    p.add_argument("--preset", default="cotton", choices=list(CLOTH))
    p.add_argument("--pin", default=None, help="vertex group (pinned = weight 1); GN cloth: sets Pin Group=@G")
    p.add_argument("--colliders", nargs="*", default=None)
    p.add_argument("--gn-cloth", default=None)
    p.add_argument("--set", nargs="*", default=None, help="GN cloth inputs Name=value or Name=@attr")
    p.add_argument("--frames", nargs=2, type=int, default=None)
    p.add_argument("--bake", action="store_true")
    p.add_argument("--to-keys", action="store_true", help="rigid bodies -> keyframes (for export)")
    p.add_argument("--save", default=None)
    bx.cli(run, p)
