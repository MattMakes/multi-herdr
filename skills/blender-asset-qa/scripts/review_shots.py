"""Render a multi-angle review contact sheet (headless-safe Workbench) for visual QA.

Modes: solid (studio light + cavity), random (color per object/part -> spot detached
parts), wire (black wireframe over solid -> topology), material (texture/material colors).
Usage:
  blender -b f.blend -P review_shots.py -- [--objects A B] [--out //review.png]
      [--views front right back left top three_quarter] [--mode solid|random|wire|material] [--res 512]
  MCP: prefer the `look` tool; this script is for agents without live viewport access.
Returns {"sheet": path, "views": [paths]} - open the PNG with your image reader.
"""
import math
import os
import sys
import tempfile
from dataclasses import dataclass, field

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

DIRS = {"front": (0, -1, 0.15), "back": (0, 1, 0.15), "right": (1, 0, 0.15), "left": (-1, 0, 0.15),
        "top": (0, -0.001, 1), "bottom": (0, 0.001, -1), "three_quarter": (1, -1, 0.6)}


def _bounds(obs):
    bpy.context.view_layer.update()  # bound_box is stale on freshly built objects
    pts = [o.matrix_world @ Vector(c) for o in obs for c in o.bound_box]
    lo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    hi = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    return (lo + hi) / 2, max((hi - lo).length / 2, 1e-3)


@dataclass
class Shot:
    views: list
    mode: str
    res: int
    out: str


@dataclass
class Saved:
    objects: list
    render: dict
    camera: object
    shading: dict
    temp: list = field(default_factory=list)


def _targets(objects):
    bx.object_mode()
    obs = bx.objects(objects, types=("MESH", "CURVE", "FONT", "SURFACE", "CURVES", "VOLUME"))
    if not obs:
        raise ValueError("nothing to render")
    return obs


def _out_path(out):
    out = bpy.path.abspath(out) if out else os.path.join(
        os.path.dirname(bpy.data.filepath) or tempfile.gettempdir(), "review_sheet.png")
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    return out


def _saved_render(r):
    return dict(engine=r.engine, rx=r.resolution_x, ry=r.resolution_y, pct=r.resolution_percentage,
                fp=r.filepath, transp=r.film_transparent)


def _saved_shading(sh):
    return dict(light=sh.light, color=sh.color_type, cavity=sh.show_cavity, outline=sh.show_object_outline)


def _snapshot(sc, obs):
    objects = [(o, "hide_render", o.hide_render) for o in sc.objects] + [(o, "color", tuple(o.color)) for o in obs]
    return Saved(objects=objects, render=_saved_render(sc.render), camera=sc.camera,
                 shading=_saved_shading(sc.display.shading))


def _render_settings(r, res):
    r.engine = "BLENDER_WORKBENCH"
    r.resolution_x = r.resolution_y = res
    r.resolution_percentage = 100
    r.film_transparent = False
    r.image_settings.media_type = "IMAGE"
    r.image_settings.file_format = "PNG"


def _shading(sh, mode):
    sh.light = "STUDIO"
    sh.show_cavity = mode in ("solid", "wire")
    sh.show_object_outline = True
    sh.color_type = {"random": "RANDOM", "material": "MATERIAL", "wire": "OBJECT"}.get(mode, "SINGLE")


def _setup(sc, obs, shot):
    for o in sc.objects:
        o.hide_render = o not in obs
    _render_settings(sc.render, shot.res)
    _shading(sc.display.shading, shot.mode)


def _wire(sc, o, thickness, temp):
    w = o.copy()
    w.data = o.data
    w.modifiers.new("QA_Wire", "WIREFRAME").thickness = thickness
    w.color = (0, 0, 0, 1)
    sc.collection.objects.link(w)
    temp.append(w)
    o.color = (0.8, 0.8, 0.8, 1)


def _wire_overlay(sc, obs, temp):
    wire_t = _bounds(obs)[1] * 0.006
    meshes = [o for o in obs if o.type == "MESH"]
    for o in meshes:
        _wire(sc, o, wire_t, temp)


def _camera(sc, temp):
    cam_data = bpy.data.cameras.new("QA_Cam")
    cam_data.lens = 50
    cam = bpy.data.objects.new("QA_Cam", cam_data)
    sc.collection.objects.link(cam)
    temp.append(cam)
    sc.camera = cam
    return cam


def _frame(cam, obs):
    center, radius = _bounds(obs)
    fov = 2 * math.atan(cam.data.sensor_width / (2 * cam.data.lens))
    dist = radius / math.sin(fov / 2) * 1.05
    cam.data.clip_end = dist * 4
    cam.data.clip_start = dist / 1000
    return center, dist


def _point(cam, v, aim):
    center, dist = aim
    d = Vector(DIRS[v] if isinstance(v, str) else v).normalized()
    cam.location = center + d * dist
    cam.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()


def _view(sc, cam, v, aim, out):
    _point(cam, v, aim)
    p = os.path.splitext(out)[0] + f"_{v}.png"
    sc.render.filepath = p
    bpy.ops.render.render(write_still=True)
    return p


def _shoot(sc, cam, obs, shot):
    aim = _frame(cam, obs)
    return [_view(sc, cam, v, aim, shot.out) for v in shot.views]


def _pixels(p, res):
    im = bpy.data.images.load(p, check_existing=False)
    a = np.empty(res * res * 4, dtype=np.float32)
    im.pixels.foreach_get(a)
    bpy.data.images.remove(im)
    return a.reshape(res, res, 4)


def _grid(n):
    cols = 2 if n <= 4 else 3
    return cols, math.ceil(n / cols)


def _cell(i, grid, res):
    cols, rows = grid
    rr, cc = rows - 1 - i // cols, i % cols  # pixel rows are bottom-up
    return slice(rr * res, (rr + 1) * res), slice(cc * res, (cc + 1) * res)


def _tile(imgs, res):
    grid = _grid(len(imgs))
    sheet = np.ones((grid[1] * res, grid[0] * res, 4), dtype=np.float32)
    for i, a in enumerate(imgs):
        sheet[_cell(i, grid, res)] = a
    return sheet, f"{grid[0]}x{grid[1]}"


def _write(sheet, out):
    im = bpy.data.images.new("QA_Sheet", sheet.shape[1], sheet.shape[0], alpha=True)
    im.pixels.foreach_set(sheet.ravel())
    im.filepath_raw = out
    im.file_format = "PNG"
    im.save()
    bpy.data.images.remove(im)


def _sheet(paths, shot):
    imgs = [_pixels(p, shot.res) for p in paths]
    sheet, layout = _tile(imgs, shot.res)
    _write(sheet, shot.out)
    return layout


def _review(sc, obs, temp, shot):
    _setup(sc, obs, shot)
    wire = shot.mode == "wire"
    if wire:
        _wire_overlay(sc, obs, temp)
    cam = _camera(sc, temp)
    paths = _shoot(sc, cam, obs, shot)
    return paths, _sheet(paths, shot)


def _drop_temp(o):
    data = o.data if o.type == "CAMERA" else None
    bpy.data.objects.remove(o)
    if data:
        bpy.data.cameras.remove(data)


def _restore_render(r, s):
    r.engine, r.resolution_x, r.resolution_y = s["engine"], s["rx"], s["ry"]
    r.resolution_percentage, r.filepath = s["pct"], s["fp"]
    r.film_transparent = s["transp"]


def _restore_shading(sh, s):
    sh.light, sh.color_type, sh.show_cavity = s["light"], s["color"], s["cavity"]
    sh.show_object_outline = s["outline"]


def _restore(sc, saved):
    for o in saved.temp:
        _drop_temp(o)
    for o, attr, value in saved.objects:
        setattr(o, attr, value)
    _restore_render(sc.render, saved.render)
    sc.camera = saved.camera
    _restore_shading(sc.display.shading, saved.shading)


def run(objects=None, out="", views=None, mode="solid", res=512, **_):
    obs = _targets(objects)
    shot = Shot(views=views or ["front", "right", "top", "three_quarter"], mode=mode, res=res, out=_out_path(out))
    sc = bpy.context.scene
    saved = _snapshot(sc, obs)
    try:
        paths, layout = _review(sc, obs, saved.temp, shot)
    finally:
        _restore(sc, saved)
    return {"ok": True, "sheet": shot.out, "views": paths, "layout": layout, "order": shot.views}


if __name__ == "__main__":
    p = bx.add_common(bx.parser(__doc__), save=False)
    p.add_argument("--out", default="")
    p.add_argument("--views", nargs="*", default=None, choices=list(DIRS))
    p.add_argument("--mode", default="solid", choices=["solid", "random", "wire", "material"])
    p.add_argument("--res", type=int, default=512)
    bx.cli(run, p)
