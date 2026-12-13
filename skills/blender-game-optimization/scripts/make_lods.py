"""Generate an LOD chain (<name>_LOD1..N) with Decimate, preserving UV seams/normals/silhouette.

Default ratios halve the triangles per level: 1.0, 0.5, 0.25, 0.125. LOD0 is the source (renamed
<base>_LOD0 if --rename). --cleanup cleans the mesh first (merge by distance, delete loose,
degenerate); --cleanup-only cleans it and makes no LODs. Decimation is COLLAPSE only. The LODs are
hidden in the viewport and the render; screen_size_hint repeats the ratio of each level.
Usage:
  blender -b f.blend -P make_lods.py -- --objects SM_Crate [--ratios 0.5 0.25 0.125]
      [--symmetry] [--cleanup | --cleanup-only] [--rename] [--collection LODs] [--save out.blend]
  MCP: import make_lods; print(make_lods.run(objects=["SM_Crate"], ratios=[0.5, 0.2]))
"""
import os
import sys
from dataclasses import dataclass, fields

import bmesh
import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402


def cleanup(ob, dist=1e-4):
    """Merge by distance, dissolve degenerate, delete loose. Returns removed vert count."""
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    n0 = len(bm.verts)
    bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=dist)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges[:], dist=dist)
    loose = [v for v in bm.verts if not v.link_faces]
    bmesh.ops.delete(bm, geom=loose, context="VERTS")
    bm.to_mesh(ob.data)
    bm.free()
    return n0 - len(ob.data.vertices)


@dataclass
class Args:
    objects: list = None
    ratios: list = None
    symmetry: bool = False
    do_cleanup: bool = False
    rename: bool = False
    collection: str = None
    cleanup_only: bool = False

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


def _prepare_src(src, base, args):
    rec = {"cleanup_removed_verts": cleanup(src)} if args.do_cleanup else {}
    if args.rename and not src.name.endswith("_LOD0"):
        src.name = f"{base}_LOD0"
    return rec


def _collection(name):
    col = bpy.data.collections.get(name) or bpy.data.collections.new(name)
    children = bpy.context.scene.collection.children
    if col.name not in children:
        children.link(col)
    return col


def _drop(name):
    objects = bpy.data.objects
    old = objects.get(name)
    if old:
        objects.remove(old)


def _copy(src, name, col):
    lod = src.copy()
    lod.data = src.data.copy()
    lod.name = lod.data.name = name
    for c in [col] if col else src.users_collection:
        c.objects.link(lod)
    return lod


def _bake_modifiers(src, lod, name):
    # apply existing modifiers into the copy, then decimate
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(src.evaluated_get(dg))
    old_me, lod.data = lod.data, me
    bpy.data.meshes.remove(old_me)
    me.name = name
    lod.modifiers.clear()


def _decimate(lod, ratio, symmetry):
    d = lod.modifiers.new("Decimate", "DECIMATE")
    d.decimate_type = "COLLAPSE"
    d.ratio = ratio
    d.use_symmetry = symmetry
    d.use_collapse_triangulate = True
    _call(lod, bpy.ops.object.modifier_apply, modifier=d.name)


def _lod(src, level, col):
    name, ratio, symmetry = level
    _drop(name)
    lod = _copy(src, name, col)
    _bake_modifiers(src, lod, name)
    _decimate(lod, ratio, symmetry)
    lod.hide_set(True)
    lod.hide_render = True
    return bx.mesh_tris(lod, evaluated=False)


def _levels(base, ratios, symmetry):
    return {f"LOD{i}": (f"{base}_LOD{i}", ratio, symmetry) for i, ratio in enumerate(ratios, start=1)}


def _lods(src, levels, col):
    out = {}
    for key, level in levels.items():
        out[key] = _lod(src, level, col)
    return out


def _chain(src, ratios, args):
    base = src.name.split("_LOD")[0]
    rec = _prepare_src(src, base, args)
    col = _collection(args.collection) if args.collection else None
    rec["LOD0"] = bx.mesh_tris(src)
    rec.update(_lods(src, _levels(base, ratios, args.symmetry), col))
    return rec


def _result(out, ratios):
    return {"ok": True, "lods": out,
            "screen_size_hint": {f"LOD{i}": r for i, r in enumerate(ratios, start=1)},
            "note": "LODs are hidden: unhide one at a time to check its silhouette (look/review_shots) and UV "
                    "seams; LOD3+ may need a billboard/imposter"}


def run(**kw):
    args = Args.of(kw)
    bx.object_mode()
    if args.cleanup_only:
        return {"ok": True, "cleanup_removed_verts": {ob.name: cleanup(ob) for ob in bx.objects(args.objects)}}
    ratios = args.ratios or [0.5, 0.25, 0.125]
    out = {}
    for src in bx.objects(args.objects):
        out[src.name] = _chain(src, ratios, args)
    return _result(out, ratios)


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__))
    p.add_argument("--ratios", nargs="*", type=float, default=None)
    p.add_argument("--symmetry", action="store_true")
    p.add_argument("--cleanup", dest="do_cleanup", action="store_true")
    p.add_argument("--cleanup-only", action="store_true")
    p.add_argument("--rename", action="store_true")
    p.add_argument("--collection", default=None)
    bx.cli(run, p)
