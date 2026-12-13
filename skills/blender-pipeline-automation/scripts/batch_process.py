"""Batch over many files in one Blender process: convert formats, inventory report, or run any
skill script's run(**kwargs) per file and save. Sharding for parallel processes.

Inputs: .blend .fbx .glb .gltf .obj .stl .ply .usd .usda .usdc .usdz .abc (folder, glob, or list)
Usage:
  blender -b -P batch_process.py -- --in "assets/**/*.fbx" --op convert --to glb --out export/
  blender -b -P batch_process.py -- --in assets/ --op report
  blender -b -P batch_process.py -- --in "src/*.blend" --op script --script ../blender-asset-qa/scripts/qa_check.py
      --kwargs '{"profile":"game"}' [--save-to out/]
  parallel: run N processes with --shard 0/4, 1/4, 2/4, 3/4
  MCP (careful: replaces the open file): import batch_process; batch_process.run(inp="C:/assets", op="report")
--op convert needs --out and --op script needs --script. Outputs keep each file's folder path
relative to the common folder of the inputs, so equal file names in 2 folders do not collide.
An output path that equals its input, or that an earlier file of the run wrote, fails that file.
Prints one JSON line per file (@@JSON@@ when run via run_in_blender.py) and a summary.
The CLI exits 1 when any file fails.
"""
import glob
import importlib.util
import json
import os
import sys
import time
from dataclasses import dataclass, field

import bpy

sys.path.insert(0, os.path.dirname(__file__))
import _bpyx as bx  # noqa: E402

IMPORTERS = {
    ".fbx": lambda p: bpy.ops.import_scene.fbx(filepath=p),
    ".glb": lambda p: bpy.ops.import_scene.gltf(filepath=p),
    ".gltf": lambda p: bpy.ops.import_scene.gltf(filepath=p),
    ".obj": lambda p: bpy.ops.wm.obj_import(filepath=p),
    ".stl": lambda p: bpy.ops.wm.stl_import(filepath=p),
    ".ply": lambda p: bpy.ops.wm.ply_import(filepath=p),
    ".abc": lambda p: bpy.ops.wm.alembic_import(filepath=p),
    **{e: (lambda p: bpy.ops.wm.usd_import(filepath=p)) for e in (".usd", ".usda", ".usdc", ".usdz")},
}
EXPORTERS = {
    "glb": lambda p, kw: bpy.ops.export_scene.gltf(filepath=p, export_format="GLB", **kw),
    "fbx": lambda p, kw: bpy.ops.export_scene.fbx(filepath=p, **({"add_leaf_bones": False} | kw)),
    "obj": lambda p, kw: bpy.ops.wm.obj_export(filepath=p, **kw),
    "stl": lambda p, kw: bpy.ops.wm.stl_export(filepath=p, **kw),
    "usd": lambda p, kw: bpy.ops.wm.usd_export(filepath=p, **kw),
    "usdz": lambda p, kw: bpy.ops.wm.usd_export(filepath=p, **kw),
    "blend": lambda p, kw: bpy.ops.wm.save_as_mainfile(filepath=p, copy=True),
}


def gather(inp):
    items = inp if isinstance(inp, (list, tuple)) else [inp]
    files = []
    for it in items:
        it = bpy.path.abspath(it)
        if os.path.isdir(it):
            files += [os.path.join(r, f) for r, _, fs in os.walk(it) for f in fs]
        else:
            files += glob.glob(it, recursive=True)
    exts = set(IMPORTERS) | {".blend"}
    return sorted({f for f in files if os.path.splitext(f)[1].lower() in exts})


def load(path):
    ext = os.path.splitext(path)[1].lower()
    if ext == ".blend":
        bpy.ops.wm.open_mainfile(filepath=path, load_ui=False)
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        IMPORTERS[ext](path)


def inventory():
    dg = bpy.context.evaluated_depsgraph_get()
    tris, mats, dims = 0, set(), None
    for ob in bpy.context.scene.objects:
        if ob.type == "MESH":
            eo = ob.evaluated_get(dg)
            me = eo.to_mesh()
            me.calc_loop_triangles()
            tris += len(me.loop_triangles)
            eo.to_mesh_clear()
            mats |= {s.material.name for s in ob.material_slots if s.material}
    missing = [i.name for i in bpy.data.images if i.source == "FILE" and not i.packed_file
               and not os.path.exists(bpy.path.abspath(i.filepath))]
    kinds = {}
    for ob in bpy.context.scene.objects:
        kinds[ob.type] = kinds.get(ob.type, 0) + 1
    return {"objects": kinds, "tris": tris, "materials": len(mats), "images": len(bpy.data.images),
            "missing_images": missing[:10], "actions": len(bpy.data.actions)}


def _module(path):
    sys.path.insert(0, os.path.dirname(os.path.abspath(path)))
    spec = importlib.util.spec_from_file_location("batch_target", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _out_dir(path):
    if not path:
        return None
    d = os.path.abspath(bpy.path.abspath(path))
    os.makedirs(d, exist_ok=True)
    return d


def _dst(f, root, out_dir, ext):
    rel = os.path.relpath(os.path.dirname(f), root) if root else ""
    return os.path.normpath(os.path.join(out_dir, rel, os.path.splitext(os.path.basename(f))[0] + ext))


def _clash(dst, f, written):
    overwrites = dst == os.path.normpath(f)
    repeated = "was already written by an earlier file of this run" if dst in written else None
    return "would overwrite its input" if overwrites else repeated


def _target(f, root, out_dir, ext, written):
    dst = _dst(f, root, out_dir, ext)
    clash = _clash(dst, f, written)
    if clash:
        raise ValueError(f"output {dst} {clash}")
    written.append(dst)
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    return dst


@dataclass
class Args:
    inp: object = None
    op: str = "report"
    to: str = "glb"
    out: str = ""
    script: str = None
    kwargs: object = None
    save_to: str = None
    shard: str = None
    set: list = None
    stream: bool = False


@dataclass
class Job:
    args: Args
    files: list
    out_dir: str = None
    save_dir: str = None
    root: str = None
    kw: dict = None
    exp_kw: dict = None
    mod: object = None
    written: list = field(default_factory=list)


NEEDS = {"convert": ("out", "--op convert needs --out: never write into the source folder"),
         "script": ("script", "--op script needs --script")}


def _check(args):
    need, message = NEEDS.get(args.op, (None, ""))
    missing = need is not None and not getattr(args, need)
    if missing:
        raise ValueError(message)


def _shard(files, shard):
    if not shard:
        return files
    i, n = (int(x) for x in shard.split("/"))
    return files[i::n]


def _script_kwargs(kwargs):
    return json.loads(kwargs) if isinstance(kwargs, str) else (kwargs or {})


def _exporter_kwargs(pairs):
    exp_kw = dict(x.split("=", 1) for x in pairs or [])
    return {k: {"true": True, "false": False}.get(v.lower(), v) for k, v in exp_kw.items()}


def _job(args):
    files = _shard(gather(args.inp), args.shard)
    job = Job(args=args, files=files, out_dir=_out_dir(args.out), save_dir=_out_dir(args.save_to))
    job.root = os.path.commonpath([os.path.dirname(f) for f in files]) if files else None
    job.kw = _script_kwargs(args.kwargs)
    job.exp_kw = _exporter_kwargs(args.set)
    job.mod = _module(args.script) if args.op == "script" else None
    return job


def _report(f, job, rec):
    rec.update(inventory())


def _convert(f, job, rec):
    dst = _target(f, job.root, job.out_dir, "." + job.args.to, job.written)
    res = EXPORTERS[job.args.to](dst, job.exp_kw)
    rec.update(out=dst, ok=res == {"FINISHED"} and os.path.exists(dst))


def _save(f, job):
    dst = _target(f, job.root, job.save_dir, ".blend", job.written)
    bpy.ops.wm.save_as_mainfile(filepath=dst, copy=True)
    return {"saved": dst}


def _script(f, job, rec):
    rec["result"] = job.mod.run(**job.kw)
    rec.update(_save(f, job) if job.save_dir else {})


OPS = {"report": _report, "convert": _convert, "script": _script}


def _process(f, job, rec):
    load(f)
    step = OPS.get(job.args.op)
    if step:
        step(f, job, rec)
    rec.setdefault("ok", True)


def _attempt(f, job):
    rec = {"file": f}
    t = time.time()
    try:
        _process(f, job, rec)
    except Exception as e:
        rec.update(ok=False, error=f"{type(e).__name__}: {e}")
    rec["sec"] = round(time.time() - t, 2)
    return rec


def _file(f, job):
    rec = _attempt(f, job)
    if job.args.stream:  # CLI: one JSON line per file as it finishes
        bx.emit(rec)
    return rec


def _summary(results, job, t0):
    stream = job.args.stream
    return {"ok": all(r.get("ok") for r in results), "op": job.args.op, "files": len(job.files),
            "failed": [r["file"] for r in results if not r.get("ok")], "sec": round(time.time() - t0, 1),
            "results": "streamed" if stream else results}


def run(**kw):
    args = Args(**kw)
    _check(args)
    job = _job(args)
    t0 = time.time()
    results = [_file(f, job) for f in job.files]
    return _summary(results, job, t0)


if __name__ == "__main__":
    p = bx.parser(__doc__)
    p.add_argument("--in", dest="inp", nargs="+", required=True)
    p.add_argument("--op", default="report", choices=["report", "convert", "script"])
    p.add_argument("--to", default="glb", choices=list(EXPORTERS))
    p.add_argument("--out", default="")
    p.add_argument("--script", default=None)
    p.add_argument("--kwargs", default=None, help="JSON dict passed to the script's run()")
    p.add_argument("--save-to", default=None)
    p.add_argument("--shard", default=None, help="i/n")
    p.add_argument("--set", nargs="*", default=None, help="exporter kwargs key=value")
    p.set_defaults(stream=True)
    summary = {}

    def _run(**k):
        summary.update(run(**k))
        return summary

    bx.cli(_run, p)
    if summary.get("ok") is False and bpy.app.background:
        sys.exit(1)
