---
name: blender-pipeline-automation
description: Automate Blender 5.2 at scale - headless CLI flags, batch convert/inventory/run-any-skill-script over folders of .blend/.fbx/.glb/.obj/.usd, sharding, bpy pip module, library linking, path management, render-farm and CI patterns. Use for batch jobs, format conversion, library maintenance and pipeline tooling.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Pipeline Automation

Goal: process every input file with Blender running without its UI, leave the source files untouched, and get one machine-readable record per file plus a summary that names the files that failed.

The execution model is in `blender-core` (`run_in_blender.py` finds Blender and prints only the JSON results).

**Done when**
- every process ended with a summary line, and the `files` counts add up to the number of inputs you expected
- each summary has `"ok":true` and `"failed":[]`, or you reported every file in `failed` with the `error` text of its record
- the outputs are in the `--out`/`--save-to` folder and the source folder holds no new or changed file

**Order of work**
1. Check Blender: `blender --version`, or `run_in_blender.py --expr "import bpy; print(bpy.app.version_string)"` from `blender-core`, prints the version the project pins.
2. Inventory: run `--op report` on the same `--in`. Check: the summary's `files` is the count you expect and `failed` is empty.
3. Run the real op into a separate folder. Check: exit code 0.
4. Read the summary of each process against "Done when". For `--op script`, read `result` of each record as well.

**When it fails**
- Blender is not found: `blender-core` says how it is located (`$BLENDER_EXE`, `PATH`).
- The version is not the pinned one: stop and report. Do not adapt the commands to another version.
- Files failed: rerun only those, once (pass the `failed` list as `--in`; the common folder of that shorter list can be deeper, so check `out` in each record and move the file to its place in the first layout). If they fail again, report each file with its `error`. Do not edit a source file to make it load.
- Report to whoever gave you the task, and ask once, with your recommendation. With nobody to ask, record the question in your result and deliver the files that passed.

## Batch one-liners
Relative paths resolve against the working directory. Run from the project folder and give the scripts by absolute path:
```
S=/abs/path/to/skills    # the folder that holds this skill's folder and its blender-* siblings
BP=$S/blender-pipeline-automation/scripts/batch_process.py
blender -b -P $BP -- --in "assets/**/*.fbx" --op convert --to glb --out export/
blender -b -P $BP -- --in library/ --op report                                           # inventory JSON lines
blender -b -P $BP -- --in "src/*.blend" --op script \
    --script $S/blender-asset-qa/scripts/qa_check.py --kwargs '{"profile":"game"}'       # QA a whole library
blender -b -P $BP -- --in src/ --op script --script $S/blender-game-optimization/scripts/make_lods.py \
    --kwargs '{"rename":true}' --save-to processed/                                      # LODs for every file
```
Each file is streamed as one JSON line with `ok`, timing and results. Failures don't stop the batch, and the summary lists them. The CLI exits 1 when any file fails, so `--python-exit-code 1` is not needed to fail a CI job.
- Output: each result line starts with the marker `@@JSON@@`, between Blender's own console lines. Run through `blender-core/scripts/run_in_blender.py`, which prints only the results without the marker, or keep the lines with that prefix and strip it. A file record: `@@JSON@@{"file":"/p/a.fbx","out":"/p/export/a.glb","ok":true,"sec":1.2}`, with `error` when `ok` is false. The last line is the summary: `@@JSON@@{"ok":false,"op":"convert","files":2,"failed":["/p/b.fbx"],"sec":3.1,"results":"streamed"}`.
- Inputs: `.blend .fbx .glb .gltf .obj .stl .ply .abc .usd .usda .usdc .usdz` (a folder, a glob or a list). `--to`: `glb fbx obj stl usd usdz blend`.
- `--op convert` needs `--out`, and `--op script` needs `--script`. Outputs keep each file's folder path relative to the common folder of the inputs, so `a/m.fbx` and `b/m.fbx` become `out/a/m.glb` and `out/b/m.glb`. An output that would overwrite its input, or that an earlier file wrote, fails that file. The input check works only with an absolute `--in`: with a relative `--in` and `--out` on the source folder, the source is overwritten (measured).
- `--script` must define `run(**kwargs)` that returns a dict. It is called once per file, with the file already open, with the `--kwargs` JSON as its arguments. Its return value is the `result` of the record.
- `--save-to DIR` saves each processed file there as a `.blend` copy. Without it, what the script changed is not saved.
- `--set key=value` passes exporter keyword arguments (`true`/`false` become booleans). FBX export defaults to `add_leaf_bones=False`.
- From Python in a live Blender session (for example through an MCP connection): `import batch_process; batch_process.run(inp=..., op="report")`. It replaces the open file, so save the user's work first.

**Parallel**: start N processes with `--shard 0/N` … `--shard N-1/N` (Blender uses one core for Python, so processes scale with CPU/GPU count). The common folder of the inputs and the overwrite check are computed per process, after the split. So the output layout can differ between shards and 2 shards can write the same path: give each shard its own `--out`/`--save-to` folder.

## Headless CLI essentials
| Flag | Meaning |
|---|---|
| `-b` | background, no UI. Put it **first** |
| `file.blend` | open before running scripts. Order matters: args run left to right |
| `-P script.py` / `--python-expr "..."` | run Python |
| `--python-exit-code 1` | non-zero exit if the script raises (CI) |
| `--factory-startup` | ignore user prefs/add-ons (reproducible). Bundled add-ons still load |
| `--addons rigify,io_scene_fbx` | enable specific add-ons |
| `-E CYCLES -o //out/#### -F PNG -s 1 -e 10 -a` / `-f 5` | render (`blender-rendering`) |
| `--command extension build/validate/install-file` | extension tooling (`blender-addon-development`) |
| `-- --my args` | everything after `--` goes to the script (`sys.argv[sys.argv.index("--")+1:]`) |
| `--log "*"`, `--debug-python` | debugging. 5.0 changed the log format, so don't regex progress lines |
Environment variables: `BLENDER_USER_SCRIPTS`, `BLENDER_USER_EXTENSIONS`, `BLENDER_SYSTEM_PYTHON`. Use `OCIO` (the path of an OpenColorIO config file) for custom color configs.

## bpy as a Python module
Install the `bpy` wheel that matches the Blender version the project pins, with the Python version that release needs (for 5.2: `pip install bpy==5.2.*`, Python 3.13; check the wheel's page on PyPI for another release). It gives `import bpy` in plain Python, which is handy for pytest/CI/web services. It has no UI and no GPU module by default, and it's large (~300 MB). The `bpy` wheel and the CLI behave the same for data API work.

## Library patterns
- **Append/link**: `bpy.data.libraries.load(path, link=...)` (see `blender-core/references/bpy-patterns.md`). 5.2: `data_from.libraries` exposes nested library paths when loading.
- **Write a subset**: `bpy.data.libraries.write(path, {datablocks}, fake_user=True, path_remap="RELATIVE_ALL")` builds asset/library files from a session.
- **Find files**: `bpy.data.file_path_foreach(...)` (5.2 flags: `EXPAND_TOKENS` for UDIMs, `EXPAND_SEQUENCES`, `EXPAND_CACHES`), and `bpy.utils.blend_paths(absolute=True)` lists every external path.
- **Remap/relocate**: `bpy.ops.file.find_missing_files(directory=...)`, `make_paths_relative`, `pack_all`. Libraries: `lib.filepath = new; lib.reload()`.
- **Iterate every ID**: `bpy.data.all_ids` (5.2), and `bpy.data.orphans_purge(do_recursive=True)` for cleanup.

## Robustness rules
- One task per process where possible. Long Blender sessions leak (images, undo). `batch_process.py` reuses the process but resets with `read_factory_settings(use_empty=True)` / `open_mainfile`.
- Never write into the source folder by default. Use separate `--out`/`--save-to`, and save with `bpy.ops.wm.save_as_mainfile(filepath=..., copy=True)`, so the session keeps pointing at the original.
- Make scripts idempotent: re-running replaces their own outputs (named prefixes, `exist_ok`).
- Log JSON, not prose: one object per file/job, so agents and CI can parse it cheaply.
- Pin one Blender version for a project (these skills target 5.2 LTS). Record `bpy.app.version_string` + hash (`bpy.app.build_hash`) in the outputs.
- Paths: `bpy.path.abspath("//x")` is relative to the **opened** .blend. In headless batches use absolute paths, or set them after `open_mainfile`.
- GPU in containers: Cycles CUDA/OptiX needs the NVIDIA container runtime. Otherwise use CPU. EEVEE needs a GPU/EGL even headless.

## CI recipe (GitHub Actions)
Download the Linux tarball of the project's pinned version from `https://download.blender.org/release/` (for example `Blender5.2/blender-5.2.3-linux-x64.tar.xz`; check the folder listing for the current file name), cache it, then run your project's test script: `blender -b --factory-startup --python-exit-code 1 -P <your_tests>.py`. For an asset gate, run `batch_process.py --op script --script $S/blender-asset-qa/scripts/qa_check.py` as a step. It exits 1 when a file fails to load or the script raises. A QA verdict is data, not a failure: read `result.pass` of each file record.
