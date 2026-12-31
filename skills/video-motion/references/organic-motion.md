# Organic motion, impacts and plate scale

## Organic chains

Goal: a tentacle, tail, rope or cloth chain bends smoothly, with no visible segments. You decide how. This is the known-good way, with its reasons:

- Solve the chain with FABRIK inverse kinematics, with 40 or more joints and several FABRIK iterations for each frame. A low joint count makes visible notches near the root.
- Add 2 or more sine waves along the solved chain. Give the waves different frequencies, amplitudes and phases. Keep the sine displacement smaller near a fixed root.

Hard constraint, whatever the method: derive every phase from scene time, so that frame seeking stays deterministic.

## Impacts with a result

Each impact must change the scene. For example, each blow can complete 1 part of a logo. Do not use repeated impacts that leave the subject and scene unchanged.

## Plate scale

A raster plate is a bitmap image, exported frame sequence or video that the scene draws as a layer. Its natural size is its width and height in pixels in the file.

Hard rule, enforced by the gate below: do not draw a raster plate above 1.2x its natural width or height. Export plate frames at 2x when a camera move or reframe needs more scale.

You do not write `raster-sizes.json` by hand. The renderer writes it during the render: `scripts/render_frames.mjs` of the `video-render` skill, with `--raster-sizes <file>` for 1 scene, or with `--scenes timeline.json` for the film, which writes `render/raster-sizes.json`. How it samples: `horch skills read video-render references/raster-sizes.md`. The gate reads this shape:

```json
{"samples": [
  {"t_sec": 0.5, "src": "plate.png", "natural_px": [1920, 1080], "drawn_px": [2112, 1188]}
]}
```

`natural_px` and `drawn_px` are `[width, height]` in pixels. 2 fields are optional: `"sampling": "nearest"` marks pixel art, which passes at a whole-number scale, and `real_px` is the measured resolution of a plate that was enlarged before export, which the gate uses in place of `natural_px`.

Run the gate:

```sh
python3 "<skill-dir>/scripts/scan_linear_motion.py" --raster-sizes render/raster-sizes.json
```

It exits `0` when every sample passes. It exits `1` when any sample is above 1.2x or the report has 0 samples. It exits `2` when the report is missing or invalid.
