# Encoded master and derived-file gates

Run these gates on the encoded files. Do not approve values measured from an intermediate WAV or from timeline metadata. Each gate is a command and a pass value. When one fails: `SKILL.md`, "When a command or gate fails".

## Loudness and true peak

An AAC encode can raise the true peak, by up to `+4 dB` with the native ffmpeg `aac` encoder. So measure the MP4, not the WAV:

```sh
ffmpeg -hide_banner -nostats -i render/master.mp4 -map 0:a -af ebur128=peak=true -f null - 2>&1 | tail -n 12
```

Read 2 lines of the summary: `I:` under "Integrated loudness" and `Peak:` under "True peak". Pass: `I` from `-15 LUFS` through `-13 LUFS` (the target is `-14 LUFS`), and `Peak` at `-1.0` or lower. A fail is a defect of `audio/mix.wav`: its author leaves more margin below `-1.0 dBTP` in the WAV. The render scripts use the macOS `aac_at` encoder when `ffmpeg -encoders` lists it, else native `aac`.

## Frame counts

A packaging step must never cut the film. Count the decoded frames of every MP4 in `render/`:

```sh
for f in render/*.mp4; do
  printf '%s ' "$f"
  ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=nb_read_frames -of default=nokey=1:noprint_wrappers=1 "$f"
done
```

Pass: `render/master.mp4` has `round(meta.duration_sec x meta.fps)` frames, and every other line shows the same number. Run it on the master after Step 3 and on all files after Step 5.

## Audio length

The scripts never mux with `-shortest`, because it can cut the last video frames. They pad the audio to the video length with `apad,atrim=end_sample=<frames / fps * 48000>`. This pad closes only the rounding gap of the encoder. A `mix.wav` shorter than the film by more than 1 frame is an audio defect: `assemble_master.mjs` exits `1` on it, and you send it back. Do not pad it to hide the gap.

Pass: in the JSON report of `assemble_master.mjs`, `mix_sec` is at most 1 frame (`1 / meta.fps`) below `duration_sec`, and the master passes the frame-count gate.

## Real master timeline

`assemble_master.mjs` writes `timeline-master.json` next to `timeline.json` and prints its path as `master_timeline`. QA reads it, so that it checks the real master. Do not write or edit it by hand.

```sh
node -e 'console.log(require("./timeline-master.json").scenes.map((s) => s.id).join(" "))'
```

Pass: the ids, in this order, equal the `scenes[].id` of the report of the same `assemble_master.mjs` run.

## Probe frames

Probe frames are the determinism probe frames in `qa/fwd` and `qa/rev` (`SKILL.md`, Step 1). Render both folders again in every round. Do not reuse the frames of an earlier round. Pass: `diff -r qa/fwd qa/rev` exits `0`.

## Exact frame selection

This is not a gate on an output. No step of the skill cuts a clip by hand. Use it only when you must cut one yourself.

Do not use the ffmpeg `trim` filter on a clip with odd timestamps. Select exact frame numbers with `select='between(n,A,B)'`, restamp them, and write constant 60 fps:

```sh
ffmpeg -i in.mp4 -vf "select='between(n,A,B)',setpts=N/(60*TB)" -fps_mode cfr -r 60 out.mp4
```

Do not use `-fps_mode passthrough` with `-r`: that pair gives an error. Pass: `ffprobe -count_packets` on `out.mp4` gives `B - A + 1`.
