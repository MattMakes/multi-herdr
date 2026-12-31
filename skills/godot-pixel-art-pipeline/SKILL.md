---
name: godot-pixel-art-pipeline
description: >-
  Make palette-locked pixel art for a Godot game, from image-model source art or from a
  drawing script. Each asset gets an exact cell size and a fixed palette, and a check script
  proves size, palette, frame grid, outline and unchanged old atlas cells. The skill also
  covers the contrast gate against every real background, UI mockups drawn by script,
  low-poly models built from a parts table, and hitboxes measured from the art. Use it
  whenever someone wants new sprites, animation strips, tiles, icons, atlas cells, glyphs, a
  logo cutout, a silhouette or a UI mockup in a fixed palette. Also use it when someone asks
  why a sprite does not read, why the art has off-palette or soft pixels, why old atlas cells
  changed, why Godot shows a stale texture, or how to hand 3D props from an art unit to a
  code unit. Use it even if nobody says "pixel art pipeline".
---

# Pixel Art Pipeline

Goal: deliver pixel-art files that meet the written art contract, with a check script that
proves it and a look at native size that shows the art reads.

Written against **Godot 4.7**. Only the import step (10) and the font import settings depend
on the engine: confirm both against the project's own engine version.

Agents that make pixel art fail in 2 ways. Raw image-model output has too many colours, soft
edges and the wrong size. Art drawn in code from rings and blocks reads as programmer art and
fails review. This method keeps the image model for the shapes and gives the pixel rules to a
deterministic script: the script crops, resizes, keys out the background, snaps every pixel
to the palette and adds the outline. A check script then proves the asset contract, and a
human-scale look at native size proves that the art reads. The split works because each part
does the job it is good at, and a script result is the same on every run.

## Terms

- **Unit**: 1 worker (a person or an agent) with its own task and its own list of files. An
  art unit makes assets. A code unit owns game code and tests. Your task brief lists your files.
- **Atlas, cell, kind**: an atlas is 1 PNG with a grid of equal cells. A kind is 1 type of
  game object that draws its own cell.
- **Manifest**: the JSON file with 1 row per art file. Its **anchor** field says where the
  art sits in the cell: take the meaning from the project's manifest.
- **Review folder**: a git-tracked folder outside the game's asset folders, for scripts,
  previews and contact sheets. Use the project's, or name yours in your report.
- **Who to ask**: the person or unit that gave you the task. Ask once, with your
  recommendation. With nobody to ask, record the question in your result and continue with
  the steps that do not need the answer.

## When to use

- New sprites, strips, tiles, icons, glyphs or atlas cells must match a palette and a cell size.
- An existing atlas gets new cells, and the old cells must stay byte-identical.
- A logo or a sprite needs a clean transparent cutout or a 2-colour silhouette.
- A sprite, bullet or icon must read over every ground colour and UI panel.
- A UI design needs mockup images before any game code exists.
- An art unit hands low-poly models to a code unit (see Terms), or hitboxes must match the
  drawn art.

## When not to use

- The game uses high-resolution or painted art with no palette rule.
- A human artist delivers final files. Use only the check script and the import steps.
- You must judge the art in the running game window. Hand that capture to
  `godot-visual-verification`.

## Done when

- The PNG files, the manifest row and the prompt record are in the project.
- The check script prints 0 failed checks, and your report holds its output.
- The second import run has no error for the new files, and no stray preview or `.import`
  file remains.
- The contact sheet is in the review folder, and your report gives its path.
- Your report names what you hand on: the in-game capture, and each code or test change in
  a file you do not own.

Run the palette, size, manifest and import checks only. The full test suite belongs to the
unit that lands the work: its failures can have nothing to do with the art.

## Method

The steps assume an image model for the source art: any image generation tool that your
session can call. With none:

- For a small, geometric cell (a glyph, a tile, a simple icon), draw the source in a script
  (see `references/art-drawn-by-script.md`) and start at step 4.
- For a character or a prop, deliver the flat placeholder cell of the manifest row and
  report that the final art needs an image source. Review rejects such finals when a script
  draws them from simple shapes.

1. **Read the art contract.** The contract is the manifest row (path, cell size, frame count,
   frame order, anchor, owner), the palette file, the outline rule and the art direction.
   Treat it as complete. Check: you can state the exact output size and frame count. If a UI
   spec and the manifest give different sizes, keep the manifest size and report the conflict.
   If the palette file or the manifest row is missing, do not invent colours or a size. When
   you own the contract, write the palette file and the row first. Otherwise stop the art
   steps and ask for the missing file or row.
2. **Write 1 prompt per asset or per frame.** Use a shared prefix: style, camera angle, flat
   key-colour background (for example magenta), silhouette rule. Generate 1 source per frame,
   not 1 sheet for all frames. Keep the same camera, ground line and silhouette in 1
   animation. Generate in small batches. A model does not keep cells aligned in a sheet. If a
   source comes back wrong, regenerate only that frame with a stricter prompt. After 3 tries
   (a starting point that bounds the cost), stop and report the prompt and the outputs.
3. **Map and copy each output at once.** Map each generated file to its request by its
   content, because the image tool does not keep the request order. Copy each file into a
   source folder in the project with a fixed name. The image tool writes to its own folder,
   and later files hide which output is which. Check: list the folder before the next step.
4. **Pixelize each source with a script.** Goal: the same source always gives the same cell,
   and that cell passes step 7. The script crops, resizes, keys out the background, snaps
   each pixel to the nearest palette colour and adds a 1-pixel outline inside the cell, in
   that order. The decisions you make are in the pixelize entry of `references/artifacts.md`.
   Try 2 key thresholds on a hard source and compare them. Check: the output has the cell
   size and hard alpha.
5. **Look at the result.** View it at native size and at 4x to 8x with nearest-neighbour
   scale, next to existing art of the same kind. The art reads when you can name the kind at
   native size, its silhouette differs from the other kinds, and it has about as many fill
   colours as the existing art of that kind. Where it does not, do a hand pass: an edit of
   named pixels of the pixelized cell, in a pixel editor or a small script kept in the review
   folder. The generated shape stays. You only remove, move or recolour pixels, so this is
   not "art drawn by script". You decide which pixels. The art direction and the palette are
   the requester's. Add 1-pixel details after the pixelize step, not before. Automatic
   reduction to 16 px keeps too much detail, so small icons almost always need a hand pass.
6. **Assemble the strip or the atlas.** Join frames into a horizontal strip, or append cells
   to the atlas. Keep old cells at the same index. Paste the old bytes of each preserved cell.
   Do not alpha-composite over them, because a composite changes hidden pixels.
7. **Run the check script.** Copy the block of `references/script-check_art.md` into a file.
   It tests exact size, every pixel with alpha above 0 in the palette, hard alpha, the frame
   grid and count against the manifest, a closed outline, and old cells byte-identical to the
   base copy. Get the base copy with `git show '<base>:<atlas path>'`. Pass `--outline` only
   when the contract's outline rule covers the asset (sprites, icons). A ground tile fills
   its cell to the edge and fails that check: leave the option out, tile the texture 3x3 and
   look for seams. Check: 0 failed checks.
8. **Update the manifest row.** Write the frame count, the size and the description. Validate
   the JSON. If a test asserts the atlas width or the cell count and the test file is not
   yours, send its path, the old value and the new value to who gave you the task, and wait for a yes
   before the edit. Better, when the code and the test are yours, make them read the cell
   count from the manifest or the texture width, so the next append does not break them.
   Otherwise propose that in your report.
9. **Record the prompts and build a contact sheet.** The prompt record file holds each prompt,
   the source file name and any divergence. Build the contact sheet at 1x and 4x in a temp or
   review folder, never in the asset folder.
10. **Import twice.** Goal: every new PNG is imported and no preload fails. Run the headless
    Godot import: `godot-headless-runs` has the command and its flags. As of Godot 4.7 the
    first run can scan scripts before the new PNG files import, so preloads fail once: judge
    the second run. Delete stray preview PNG files and `.import` files that are not
    deliverables. A changed PNG needs an import, or Godot shows the stale texture.
11. **See it in the game.** Hand the in-game capture to `godot-visual-verification`. It stages
    the state, captures at native size and compares before and after. If your brief gives you
    the test files, add a test that each new kind draws its own cell and that 2 old kinds
    keep theirs (`godot-test-loop`). Otherwise name that test in your report.

## Pitfalls

When a check fails or the art looks wrong, find the symptom in `references/pitfalls.md`. It
gives Symptom, Cause and Fix, grouped by the step where the symptom shows.

## References

The 2 script references hold standard-library Python: copy the block of each into a file and
run it with `python3 -I`. A script that you write can use Pillow, which `-I` can fail to
import: see the "Scripts" rows of `references/pitfalls.md`.

- `references/cutouts-and-silhouettes.md`: read when a logo or sprite needs a transparent
  cutout or a flat 2-colour teaser silhouette.
- `references/art-drawn-by-script.md`: read when you draw a tiny cell, a glyph, a mockup or
  a logo concept in a script, or when a pixel font gives soft text or lacks glyphs.
- `references/readability-contrast-gate.md`: read when a sprite, bullet, icon or glyph must
  read over every background colour at 1x.
- `references/ui-mockups-by-script.md`: read when a UI spec needs mockups before game code.
- `references/low-poly-models-and-hitboxes.md`: read when an art unit hands low-poly models
  to a code unit as a parts table, or when hitboxes must match the drawn art.
- `references/script-check_art.md`: read when you check size, palette, grid, outline and
  preserved cells of an asset.
- `references/script-contrast_table.md`: read when you compute the contrast table.
- `references/artifacts.md`: read when you build the palette, the manifest or a script. It
  lists each artifact, and which scripts ship here and which you write.

## Related skills

- `godot-visual-verification`: owns the rendered in-game review: window captures at native
  1x size, before and after pairs and pixel measures. This skill owns the source assets and
  their checks (size, palette, grid, outline, preserved cells, contrast against background
  colours).
- `godot-headless-runs`: the import flags, the `.import` hygiene and tool scripts that must
  not name project classes.
- `godot-test-loop`: the tests that each kind draws its own cell and the cell-boundary tests.
- `godot-perf-measure`: the shader warm-up list for new materials, batching and the pixel-art
  camera.
- `godot-balance-model-data`: when hitbox values live in a data model, re-export through it.
- `godot-fleet-game-dev`: the contract-first split when an art unit and a code unit work in
  parallel.
