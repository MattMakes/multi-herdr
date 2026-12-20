"""Budget report: tris/verts per object, materials (draw calls), textures + VRAM, vs a platform budget.

The kind is character when a mesh has an Armature modifier, else prop; --kind overrides it.
Roblox checks each object against the 20k MeshPart limit for a prop, and the summed tris against the
body (10,742) or accessory (4,000) limit.
Usage:
  blender -b f.blend -P mesh_stats.py -- [--objects A B] [--budget mobile|roblox|console|pc|vr|web]
      [--kind character|prop|accessory]
  MCP: import mesh_stats; print(mesh_stats.run(budget="mobile"))
"""
import os
import sys
from dataclasses import dataclass, field

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

# per-ASSET guidance, not hard engine limits (Roblox: 20k tris/mesh, 10,742 tris/R15 body - Creator Hub)
BUDGETS = {
    "mobile":  {"char_tris": 15000, "prop_tris": 3000, "materials": 2, "tex": 1024, "bones": 75},
    "roblox":  {"char_tris": 10742, "prop_tris": 20000, "accessory_tris": 4000, "per_part": True,
                "materials": 1, "tex": 1024, "bones": None},
    "web":     {"char_tris": 30000, "prop_tris": 10000, "materials": 2, "tex": 2048, "bones": 100},
    "vr":      {"char_tris": 40000, "prop_tris": 10000, "materials": 3, "tex": 2048, "bones": 100},
    "console": {"char_tris": 80000, "prop_tris": 30000, "materials": 4, "tex": 4096, "bones": 250},
    "pc":      {"char_tris": 150000, "prop_tris": 50000, "materials": 6, "tex": 4096, "bones": 300},
}


def _vram(img):
    w, h = img.size
    bpp = 16 if img.is_float else 4
    return w * h * bpp * 4 / 3  # + mip chain, uncompressed upper bound


def _tri_over(b, kind, per, total_tris):
    if kind == "prop" and b.get("per_part"):
        return [f"{n}: tris {p['tris']} > {b['prop_tris']}" for n, p in per.items() if p["tris"] > b["prop_tris"]]
    lim = b["char_tris"] if kind == "character" else b.get(f"{kind}_tris", b["prop_tris"])
    return [f"tris {total_tris} > {lim}"] if total_tris > lim else []


def _tris(ob):
    eo = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = eo.to_mesh()
    me.calc_loop_triangles()
    t, v = len(me.loop_triangles), len(me.vertices)
    eo.to_mesh_clear()
    return t, v


def _node_images(m):
    nodes = m.node_tree.nodes if m.node_tree else []
    return [n.image for n in nodes if n.type == "TEX_IMAGE" and n.image]


def _images(used):
    return [img for m in used for img in _node_images(m)]


def _armature(ob):
    return next((m.object for m in ob.modifiers if m.type == "ARMATURE" and m.object), None)


def _row(ob, used, t, v):
    return {"tris": t, "verts": v, "materials": len(used),
            "modifiers": [m.type for m in ob.modifiers],
            "uv_maps": len(ob.data.uv_layers), "shape_keys":
            len(ob.data.shape_keys.key_blocks) if ob.data.shape_keys else 0}


@dataclass
class Scan:
    per: dict = field(default_factory=dict)
    mats: set = field(default_factory=set)
    imgs: set = field(default_factory=set)
    tris: int = 0
    verts: int = 0
    is_char: bool = False

    def add(self, ob):
        t, v = _tris(ob)
        used = {s.material for s in ob.material_slots if s.material}
        self.mats |= used
        self.imgs.update(_images(used))
        self.is_char |= _armature(ob) is not None
        self.per[ob.name] = _row(ob, used, t, v)
        self.tris += t
        self.verts += v


def _bones(obs):
    return max((len(m.object.data.bones) for ob in obs for m in ob.modifiers
                if m.type == "ARMATURE" and m.object), default=0)


def _textures(imgs):
    return [{"name": i.name, "size": list(i.size), "mb": round(_vram(i) / 2**20, 1)} for i in imgs]


def _vram_mb(imgs):
    return round(sum(_vram(i) for i in imgs) / 2**20, 1)


def _report(scan, obs, kind):
    bones = _bones(obs)
    tex = _textures(scan.imgs)
    return {"ok": True, "objects": scan.per, "total_tris": scan.tris, "total_verts": scan.verts,
            "draw_calls_est": sum(p["materials"] or 1 for p in scan.per.values()),
            "unique_materials": len(scan.mats), "textures": tex,
            "texture_vram_mb_uncompressed": _vram_mb(scan.imgs),
            "bones": bones, "kind": kind or ("character" if scan.is_char else "prop")}


def _limits(b, mats, tex, bones):
    big = [t["name"] for t in tex if max(t["size"]) > b["tex"]]
    mat_over = [f"materials {len(mats)} > {b['materials']} (merge/atlas)"] if len(mats) > b["materials"] else []
    tex_over = [f"textures > {b['tex']}px: {big}"] if big else []
    bone_over = [f"bones {bones} > {b['bones']}"] if b["bones"] and bones > b["bones"] else []
    return mat_over + tex_over + bone_over


def _budget(budget, rep, scan):
    b = BUDGETS[budget]
    over = _tri_over(b, rep["kind"], scan.per, scan.tris) + _limits(b, scan.mats, rep["textures"], rep["bones"])
    return {"name": budget, "limits": b, "over": over, "pass": not over}


def run(objects=None, budget=None, kind=None, **_):
    bx.object_mode()
    obs = bx.objects(objects, types=("MESH",))
    scan = Scan()
    for ob in obs:
        scan.add(ob)
    rep = _report(scan, obs, kind)
    if budget:
        rep["budget"] = _budget(budget, rep, scan)
    return rep


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__), save=False)
    p.add_argument("--budget", choices=list(BUDGETS), default=None)
    p.add_argument("--kind", choices=["character", "prop", "accessory"], default=None)
    bx.cli(run, p)
