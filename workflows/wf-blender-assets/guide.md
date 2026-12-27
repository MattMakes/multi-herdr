# Make 3D assets in Blender

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-blender-assets`.

## When to use it

Use it to make 1 or more 3D assets for Godot, Unreal, a web page, a rendered picture or shot, or a 3D printer. Use it also to repair a mesh so that it can be printed.

Use another workflow in these cases:

- You want the whole game and not only its assets: `wf-godot-game` or `wf-unreal-game`.
- The result is a film with a story or a voice: `wf-video`.

The workflow has 1 target in each run, and it has no answer for Unity or Roblox.

## What you get

- For each asset, its exported file, its `.blend` file, its textures and the script that makes it again.
- `docs/assets/01-brief.md`, with the asset list, the style, the sizes and the budgets.
- `docs/assets/05-qa.md`, with each measured number next to its budget, the path of each review render and the result of each import test.
- For a printer, 1 file for each part in millimetres, and `docs/assets/04-print.md` with the checks, the fixes and the warnings.
- A pull request of the run.

The review renders, the final pictures and the shots are not in git. They are in the folder of the plan, for example `ai_docs/plans/my-assets/`. The final pictures and shots are in its folder `renders`.

The workflow does not download assets, put the assets into your game, upload a file or start a printer.

## Before you start

**Blender.** Install Blender 5.2. The skills of this workflow are written for that version. To see if horch finds Blender, run this command:

```
horch workflow check wf-blender-assets --tools
```

**More programs.** `check --tools` looks only for Blender. Some answers need more:

- `godot`: with Godot on this computer, the last review also imports each file into an empty Godot project. Without Godot, the report says that the engine was not tested.
- `unreal`: `blender-artist` needs `git-lfs` and the file `.agents/ue-project-context.md`. Without that file, `blender-builder` does the work.
- `render`: a shot needs `ffmpeg`, `ffprobe` and `python3`.

**Large files.** `.blend` files and textures can be large. If you want Git LFS for them, add its rules to `.gitattributes` before the run.

**The request.** Name each asset, its size in real units and the file names that your game expects. For a printer, name the process (FDM or resin), the build volume, the smallest wall and the mesh to start from, if you have one. The brief marks each value that you leave out as an assumption.

**Check command.** For an empty folder, pass `sh scripts/check.sh`, and the first worker that makes an asset writes that file. For a repository with a `project.godot`, horch finds a check itself, and you can leave out `--check`.

Start the plan with your answers:

```
horch workflow plan wf-blender-assets --answer target=godot --answer rigged=no --answer animated=no --check "sh scripts/check.sh" --out ai_docs/plans/my-assets/
```

Replace `my-assets` with a short name for the run. An answer that you leave out gets its default. To see the plan and write nothing, add `--dry-run`.

**Access.** No account and no network access.

**Cost.** The estimate for 1 crate with 2 levels of detail is 6 sessions and 31 USD at list price, with no fix round. Each fix round adds about 7 USD. Each asset adds at least 1 session. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order fixes the numbers first, because a wrong size or budget means a new model.

1. **Decide (01, 02).** The brief gives all assets 1 style and gives each asset its limits. The tickets come next, 1 for each asset.
2. **Build (03 or 04).** For an engine, a web page or a render, phase 03 builds the assets in parallel. For a printer, phase 04 takes the place of phases 02 and 03. A printable part needs closed walls and a real size in millimetres, and it needs no textures or levels of detail.
3. **Prove (05).** Another worker measures the exported files, looks at them from several sides and loads them in a new process. An asset can look right in its `.blend` file and be wrong after the export.

## Questions and gates

Each question has a default, so you can start with no answer.

- `target`: the default is `godot`. Choose `render` when the result is a picture or a short shot and no engine loads the asset. Choose `print` for a 3D printer.
- `rigged`: say `yes` for a character or another asset that bends. A door that turns does not need a skeleton.
- `animated`: say `yes` when the asset has clips, and name each clip in the request. An asset can move without a skeleton.

With `target=print`, keep `rigged` and `animated` at `no`.

The run stops 1 time for you, before the build: "Approve the brief docs/assets/01-brief.md and the tickets in docs/assets/tickets/?" Look first at the assumptions in the brief, then at the sizes, the budgets and the file names. The gate has no time limit and no default answer.

With `target=print`, the run has no gate. Read `docs/assets/01-brief.md` while phase 04 works, and tell the orchestrator at once when a size, a wall or the build volume is wrong.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check "sh scripts/check.sh"`, as in "Before you start".
- **A worker reports that Blender is absent.** Install Blender, or set `BLENDER_PATH` to its program file in the shell that starts the fleet. Then tell the orchestrator to continue.
- **You do not like the style or a budget.** Say no at the gate and name the asset and the value. The build does not start, and the orchestrator queues a fix.
- **horch refuses the ticket map.** A ticket names a teammate outside the team, has no check, or shares a file with a parallel ticket. The orchestrator sends the map back for a correction.
- **The last review asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you. Read the open lines `- [ ]` of the report before you say yes.
- **The numbers are right and the asset looks wrong.** Open the renders that `docs/assets/05-qa.md` names. Tell the orchestrator which asset is wrong, from which side, and what you expect.
- **The report says "not tested in the engine".** The engine was absent, or no worker could start it. Import the file yourself before you merge the pull request.
- **A printable part has thin walls near a sharp edge.** This is a true result. Accept a rounder or thicker edge, or ask for a larger part.

## Next workflow

- `wf-godot-game` or `wf-unreal-game`: to build the game that uses the assets.
- `wf-new-feature`: to put the assets into a game that exists.
- `wf-video`: to show the assets in a film.
