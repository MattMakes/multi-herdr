#!/usr/bin/env python3
"""Frames, contact sheets and crops from videos or images.

Needs ffmpeg, no Pillow. Default output: a new temp folder. Exit 2: bad input.

  frames.py extract clip.mp4 --at 1.0,2.5 --crop 640:360:0:0
  frames.py sheet clip.mp4 --count 12 --out sheet.png
  frames.py crop frame.png --rect 200:120:40:60 --scale 4
"""

import argparse
import math
import shutil
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from qa_video import InputError, draw_label, ffmpeg, ffprobe, stamp, stream, stream_duration, write_png

LONG_SIDE, GAP, LABEL_H, MIN_TILE = 1568, 4, 24, 120
IMAGES = {".png", ".jpg", ".jpeg", ".webp", ".bmp"}


def box(text):
    parts = [int(n) for n in text.split(":")]
    if len(parts) != 4 or min(parts) < 0 or 0 in parts[:2]:
        raise argparse.ArgumentTypeError("use w:h:x:y in pixels")
    return parts


def seconds(text):
    return [float(n) for n in text.split(",")]


def positive(text):
    if int(text) < 1:
        raise argparse.ArgumentTypeError("use 1 or more")
    return int(text)


def pick_times(args, path):
    duration = stream_duration(ffprobe(path), "video")
    times = args.at or [duration * (i + 0.5) / args.count for i in range(args.count)]
    for t in times:
        if not 0 <= t < duration:
            raise InputError(f"time {t} is outside 0 to {duration:.3f} s")
    return times


def wanted(args):
    for path in args.source:
        if path.suffix.lower() in IMAGES:
            yield path, None, path.stem
        else:
            yield from ((path, t, stamp(t)) for t in pick_times(args, path))


def frame_size(path, rect):
    video = stream(ffprobe(path), "video")
    w, h = video["width"], video["height"]
    if rect and (rect[0] + rect[2] > w or rect[1] + rect[3] > h):
        raise InputError(f"the box leaves the {w}x{h} frame of {path}")
    return rect[:2] if rect else [w, h]


def decode(path, t, rect, size, flags, *output):
    seek = [] if t is None else ["-ss", f"{t:.6f}"]
    crop_filter = ["crop=" + ":".join(map(str, rect)) + ":exact=1"] if rect else []
    chain = ",".join([*crop_filter, f"scale={size[0]}:{size[1]}:flags={flags}"])
    done = ffmpeg("-v", "error", "-y", *seek, "-i", str(path), "-vf", chain,
                  "-frames:v", "1", "-update", "1", *output, binary=True)
    if done.returncode:
        raise InputError(done.stderr.decode(errors="replace").strip())
    return done.stdout


def save(path, t, rect, size, flags, out):
    out.parent.mkdir(parents=True, exist_ok=True)
    out.unlink(missing_ok=True)
    decode(path, t, rect, size, flags, str(out))
    if not out.is_file():
        raise InputError(f"no frame at {t} s in {path}")
    print(out)


def temp_dir():
    return Path(tempfile.mkdtemp(prefix="frames-"))


def extract(args):
    out = args.out or temp_dir()
    for i, (path, t, _) in enumerate(wanted(args)):
        w, _ = frame_size(path, args.crop)
        name = path.stem if t is None else f"{path.stem}-{t:.3f}"
        save(path, t, args.crop, (args.width or w, -1), "area", out / f"{i:03d}-{name}.png")


def layout(count, ratio):
    def fit(cols):
        rows = math.ceil(count / cols)
        by_height = ((LONG_SIDE + GAP) // rows - GAP - LABEL_H) / ratio
        return min((LONG_SIDE + GAP) // cols - GAP, int(by_height)), cols, rows
    return max(map(fit, range(1, count + 1)))


def sheet(args):
    items = [(*item, *frame_size(item[0], args.crop)) for item in wanted(args)]
    ratio = max(h / w for *_, w, h in items)
    tile_w, cols, rows = layout(len(items), ratio)
    if tile_w < MIN_TILE:
        raise InputError(f"{len(items)} frames do not fit; make 2 sheets")
    tile_w = min(tile_w, args.width or max(w for *_, w, _ in items))
    tile_h = int(tile_w * ratio)
    step_x, step_y = tile_w + GAP, tile_h + LABEL_H + GAP
    width, height = cols * step_x - GAP, rows * step_y - GAP
    canvas = bytearray(b"\x10" * (width * height * 3))
    for i, (path, t, label, w, h) in enumerate(items):
        x, y = i % cols * step_x, i // cols * step_y
        fit_h = max(1, int(tile_w * h / w))
        rgb = decode(path, t, args.crop, (tile_w, fit_h), "area", "-f", "rawvideo", "-pix_fmt", "rgb24", "-")
        if len(rgb) != tile_w * fit_h * 3:
            raise InputError(f"no frame at {t} s in {path}")
        for row in range(fit_h):
            start = ((y + row) * width + x) * 3
            canvas[start:start + tile_w * 3] = rgb[row * tile_w * 3:(row + 1) * tile_w * 3]
        draw_label(canvas, width, x, y + tile_h, [label], tile_w)
    out = args.out or temp_dir() / "sheet.png"
    write_png(out, width, height, bytes(canvas))
    print(f"{out} {width}x{height} {len(items)} tiles")


def crop(args):
    w, h = frame_size(args.source[0], args.rect)
    path, t, _ = next(wanted(args))
    size = (w * args.scale, h * args.scale)
    save(path, t, args.rect, size, "neighbor", args.out or temp_dir() / "crop.png")


def parse():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True, metavar="extract|sheet|crop")
    for handler, count in ((extract, 8), (sheet, 12), (crop, 1)):
        sub = commands.add_parser(handler.__name__)
        sub.set_defaults(handler=handler)
        sub.add_argument("source", nargs=1 if handler is crop else "+", type=Path, help="video or image")
        sub.add_argument("--at", type=seconds, help="seconds: 1.0,2.5")
        sub.add_argument("--count", type=positive, default=count, help="evenly spaced frames")
        sub.add_argument("--out", type=Path, help="folder" if handler is extract else "PNG")
        if handler is crop:
            sub.add_argument("--rect", type=box, required=True, metavar="W:H:X:Y")
            sub.add_argument("--scale", type=positive, default=1, help="nearest-neighbour zoom")
        else:
            sub.add_argument("--crop", type=box, metavar="W:H:X:Y")
            sub.add_argument("--width", type=positive, help="frame or tile width")
    return parser.parse_args()


def main():
    args = parse()
    for tool in ("ffmpeg", "ffprobe"):
        if not shutil.which(tool):
            raise InputError(f"{tool} is not on PATH; run: brew install ffmpeg")
    args.handler(args)


if __name__ == "__main__":
    try:
        main()
    except InputError as error:
        print(f"frames: {error}", file=sys.stderr)
        sys.exit(2)
