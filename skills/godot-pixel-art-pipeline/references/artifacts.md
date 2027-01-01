# Artifacts to build

The skill ships the source of the check script and the contrast table. Each other script
below has no source here. You write it in the project with the Python standard library or
Pillow, from the steps that the bullet names. The Method steps are in `SKILL.md`.

- **Palette file**: 1 hex colour per line. It is the single source for every check and script.
- **Art manifest**: JSON with 1 row per file: path, cell size, frame count, frame order,
  anchor, owner, description. Code and tests read cell counts from it.
- **Pixelize script** (you write it, from Method step 4): source image in, exact-size
  palette-locked cell out. Options for the size, the key colour, the key threshold, the
  outline colour, the anchor and a preview. Two things are fixed, because the check script
  tests them: the output has exactly the cell size, with the outline inside it, and every
  alpha value is 0 or 255. The rest is yours to decide. Starting points, to change when a
  source needs it (note the change in the prompt record):
  - Crop to the bounds of the pixels that are not the key colour, not to a fixed box, so
    the subject fills the cell.
  - Resize to the cell size minus the room that the outline needs, and place the art by
    the anchor of the manifest row.
  - Key: a pixel is background when its colour distance to the key colour is under the
    key threshold.
  - Snap: take the palette colour with the smallest RGB distance.
  - Add the outline last, in the outline colour, so no later step changes it.
- **Prompt record**: 1 Markdown file per asset group, with the shared prefix, each prompt,
  the source file name and the divergences.
- **Check script**: size, palette, hard alpha, grid, outline and preserved cells, with PASS or
  FAIL lines and a non-zero exit. `script-check_art.md` holds a standard-library version.
- **Contact sheet script** (you write it, from Method steps 5, 7 and 9): new art at 1x and
  4x next to existing art of the same kind, with 3x3 tiles for ground textures. It writes to
  a temp or review folder.
- **Contrast table**: fills and outline against each background, with a PASS or FAIL per row.
  `script-contrast_table.md` holds a standard-library version.
- **Placeholder script** (you write it, from the end of `art-drawn-by-script.md`): 1 flat
  cell per manifest row, so code can land before the art.
- **Cutout script** (you write it, from steps 4 to 6 of `cutouts-and-silhouettes.md`):
  removes near-background shades, rebuilds the outline, makes previews.
- **Parts table**: per model, the units, and per part the shape, size, position, rotation and
  atlas cell, plus the moving parts. A contract test reads it.
- **Hitbox measure script** (you write it, from step 2 of the "Hitboxes from the art"
  section of `low-poly-models-and-hitboxes.md`): reads the parts table or the opaque bounds
  and prints the sizes.
