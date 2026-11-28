#!/usr/bin/env python3
"""Assemble the 3 highlight-reel cuts of 1 game from its edited parts.

<reel-dir> holds these parts in src/ (each video 1920x1080 or a size that scales to it):
  intro.mp4        studio intro, used in full (not needed with --only steam-optimized)
  title.mp4        the title screen of the game, at least 4.3 s
  gameplay.mp4     the edited gameplay, 28 to 34 s, with game music and effects
  end-cta.mp4      end card with the call to action (external cut); a .png is held for 7.0 s
  end-hold.mp4     logo hold (both store cuts); a .png is held for 3.0 s
  end_audio.wav    audio under the end card, at least 7.0 s

It writes into <reel-dir>:
  <slug>-reel-external.mp4         intro, title 3.9 s, gameplay, end-cta 7.0 s
  <slug>-reel-steam.mp4            intro, title 3.9 s, gameplay, end-hold 3.0 s
  <slug>-reel-steam-optimized.mp4  title 2.5 s, gameplay, end-hold 3.0 s
  <slug>-reel-<cut>-contact.png    1 frame per 2 s of each cut

Crossfades: intro to title 0.4 s, title to gameplay 0.3 s, gameplay to end 0.4 s.
Output: H.264 High, yuv420p, CRF 18, 60 fps, AAC 192k 48 kHz stereo, -14 LUFS.
It measures each cut and prints JSON. Exit 0: each cut passes. Exit 1: a cut
fails a check, or ffmpeg fails. Exit 2: a part is missing or too short.
"""
import argparse
import itertools
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

FADE_INTRO, FADE_TITLE, FADE_END = 0.4, 0.3, 0.4
TITLE_FULL, TITLE_SHORT = 3.9, 2.5
END_LENGTH = {"end-cta": 7.0, "end-hold": 3.0}
MIN_LENGTH = {"title": 4.3, "end_audio": 7.0}
SUFFIXES = {"end_audio": [".wav"], "end-cta": [".mp4", ".png"], "end-hold": [".mp4", ".png"]}
FIXED_LENGTH = {"title-full": TITLE_FULL + FADE_INTRO, "title-short": TITLE_SHORT, **END_LENGTH}
TARGET_LUFS = -14.0
STORE_FADES = [FADE_INTRO, FADE_TITLE, FADE_END]
MASTER_CODEC = [
    "-c:v", "libx264", "-profile:v", "high", "-preset", "slow", "-crf", "18",
    "-pix_fmt", "yuv420p", "-r", "60", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
]
CUTS = {
    "external": (["intro", "title-full", "gameplay", "end-cta"], STORE_FADES),
    "steam": (["intro", "title-full", "gameplay", "end-hold"], STORE_FADES),
    "steam-optimized": (["title-short", "gameplay", "end-hold"], STORE_FADES[1:]),
}
AUDIO_TAIL = "aresample=48000,aformat=channel_layouts=stereo,apad"


def fail(message, code):
    print(f"error: {message}", file=sys.stderr)
    sys.exit(code)


def run(cmd):
    result = subprocess.run([str(c) for c in cmd], capture_output=True, text=True)
    if result.returncode != 0:
        fail(f"{' '.join(map(str, cmd[:4]))} ...\n{result.stderr[-2000:]}", 1)
    return result


def probe(path, stream, entry):
    cmd = ["ffprobe", "-v", "error"]
    if stream:
        cmd += ["-select_streams", stream]
    out = run(cmd + ["-show_entries", entry, "-of", "csv=p=0", path]).stdout
    return out.strip().split("\n")[0].rstrip(",")


def seconds(path, stream="v:0"):
    value = probe(path, stream, "stream=duration")
    if value in ("", "N/A"):
        value = probe(path, None, "format=duration")
    return float(value)


def find_part(src, name):
    paths = [src / f"{name}{suffix}" for suffix in SUFFIXES.get(name, [".mp4"])]
    return next((path for path in paths if path.is_file()), None)


def source_name(part):
    return "title" if part.startswith("title-") else part


def find_parts(src, cuts):
    names = {source_name(p) for cut in cuts for p in CUTS[cut][0]} | {"end_audio"}
    parts = {name: find_part(src, name) for name in sorted(names)}
    missing = [name for name, path in parts.items() if path is None]
    if missing:
        fail(f"missing in {src}: {', '.join(missing)}", 2)
    return parts


def check_lengths(parts):
    minimums = MIN_LENGTH | END_LENGTH
    timed = [n for n in minimums.keys() & parts.keys() if parts[n].suffix != ".png"]
    short = [f"{parts[n].name} is shorter than {minimums[n]} s" for n in timed
             if seconds(parts[n]) < minimums[n]]
    if short:
        fail("; ".join(sorted(short)), 2)
    length = seconds(parts["gameplay"])
    if not 28.0 <= length <= 34.5:
        print(f"warning: gameplay.mp4 is {length:.1f} s; the target is 28 to 34 s", file=sys.stderr)


def video_filter(scaler):
    return (
        f"scale=1920:1080:force_original_aspect_ratio=decrease:flags={scaler},"
        "pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=black,fps=60,format=yuv420p,setsar=1"
    )


def part_length(part, parts):
    return FIXED_LENGTH.get(part) or seconds(parts[source_name(part)])


def audio_input(part, parts):
    if part in END_LENGTH:
        return ["-i", parts["end_audio"]], "1:a:0"
    if probe(parts[source_name(part)], "a:0", "stream=codec_type") == "audio":
        return [], "0:a:0"
    return ["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"], "1:a:0"


def normalize(part, parts, out, scaler):
    source = parts[source_name(part)]
    loop = ["-loop", "1", "-framerate", "60"] if source.suffix == ".png" else []
    extra, audio_map = audio_input(part, parts)
    run(["ffmpeg", "-v", "error", "-y", *loop, "-i", source, *extra,
         "-map", "0:v:0", "-map", audio_map, "-t", f"{part_length(part, parts):.3f}",
         "-vf", video_filter(scaler), "-af", AUDIO_TAIL,
         "-c:v", "libx264", "-preset", "medium", "-crf", "14",
         "-c:a", "pcm_s16le", out])


def measure_loudnorm(cmd):
    text = run(cmd).stderr
    return json.loads(text[text.rindex("{"):text.rindex("}") + 1])


def loudnorm(target, measured):
    base = f"loudnorm=I={target}:TP=-1.5:LRA=20"
    if measured is None:
        return f"{base}:print_format=json"
    return (
        f"{base}:measured_I={measured['input_i']}:measured_TP={measured['input_tp']}"
        f":measured_LRA={measured['input_lra']}:measured_thresh={measured['input_thresh']}"
        f":offset={measured['target_offset']}:linear=true,aresample=48000"
    )


def is_silent(measured):
    return "inf" in measured["input_i"]


def level(path, target=-16):
    """Level 1 part, so quiet game audio does not force the last pass past its peak limit."""
    measured = measure_loudnorm(["ffmpeg", "-hide_banner", "-nostats", "-i", path, "-vn",
                                 "-af", loudnorm(target, None), "-f", "null", "-"])
    if is_silent(measured):
        return
    leveled = path.with_suffix(".leveled.mov")
    run(["ffmpeg", "-v", "error", "-y", "-i", path, "-map", "0:v", "-map", "0:a",
         "-c:v", "copy", "-c:a", "pcm_s16le", "-af", loudnorm(target, measured), leveled])
    leveled.replace(path)


def fade_offsets(lengths, fades):
    steps = [length - fade for length, fade in zip(lengths, fades)]
    return list(itertools.accumulate(steps))


def fade_graph(lengths, fades):
    links = list(enumerate(zip(fades, fade_offsets(lengths, fades)), start=1))
    video = [f"[{'0:v' if i == 1 else f'v{i - 1}'}][{i}:v]xfade=transition=fade:duration={fade}"
             f":offset={offset:.3f}[v{i}]" for i, (fade, offset) in links]
    audio = [f"[{'0:a' if i == 1 else f'a{i - 1}'}][{i}:a]acrossfade=d={fade}:c1=tri:c2=tri[a{i}]"
             for i, (fade, _) in links]
    return video, audio


def measure_chain(files, audio, last):
    inputs = [x for f in files for x in ("-vn", "-i", f)]
    graph = ";".join(audio + [f"{last}{loudnorm(TARGET_LUFS, None)}[m]"])
    return measure_loudnorm(["ffmpeg", "-hide_banner", "-nostats", *inputs,
                             "-filter_complex", graph, "-map", "[m]", "-f", "null", "-"])


def assemble(files, fades, out):
    video, audio = fade_graph([seconds(f) for f in files], fades)
    last = f"[a{len(fades)}]"
    measured = measure_chain(files, audio, last)
    gain = "anull" if is_silent(measured) else loudnorm(TARGET_LUFS, measured)
    graph = ";".join(video + audio + [f"{last}{gain}[aout]"])
    inputs = [x for f in files for x in ("-i", f)]
    run(["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex", graph,
         "-map", f"[v{len(fades)}]", "-map", "[aout]", *MASTER_CODEC, out])


def contact_sheet(video, out):
    rows = max(1, -(-int(seconds(video) // 2 + 1) // 6))
    run(["ffmpeg", "-v", "error", "-y", "-i", video,
         "-vf", f"fps=1/2,scale=384:-1,tile=6x{rows}", "-frames:v", "1", out])


def ebur128(path):
    text = run(["ffmpeg", "-hide_banner", "-nostats", "-i", path, "-vn",
                "-af", "ebur128=peak=true", "-f", "null", "-"]).stderr
    summary = text[text.rindex("Summary:"):]
    loud = re.search(r"I:\s+(\S+) LUFS", summary)
    peak = re.search(r"Peak:\s+(\S+) dBFS", summary)
    return float(loud.group(1)), float(peak.group(1))


def find_faults(lufs, peak, drift, size):
    checks = [
        (abs(lufs - TARGET_LUFS) > 1.0, "loudness is not -14 LUFS +-1"),
        (peak > -1.0, "true peak is above -1.0 dBTP"),
        (drift > 0.1, "audio and video lengths differ by more than 0.1 s"),
        (size != "1920,1080", "size is not 1920x1080"),
    ]
    return [message for failed, message in checks if failed]


def check_cut(path):
    lufs, peak = ebur128(path)
    video, audio = seconds(path), seconds(path, "a:0")
    size = probe(path, "v:0", "stream=width,height")
    return {"file": path.name, "video_sec": round(video, 2), "audio_sec": round(audio, 2),
            "lufs": lufs, "true_peak": peak,
            "fails": find_faults(lufs, peak, abs(video - audio), size)}


def cut_path(reel_dir, slug, cut):
    return reel_dir / f"{slug}-reel-{cut}.mp4"


def plan_cut(cut, out, parts):
    names, fades = CUTS[cut]
    total = sum(part_length(p, parts) for p in names) - sum(fades)
    return {"file": str(out), "parts": names, "expected_sec": round(total, 2)}


def prepare(cuts, parts, scaler, tmp):
    ready = {p: Path(tmp) / f"{p}.mov" for cut in cuts for p in CUTS[cut][0]}
    for part, path in ready.items():
        normalize(part, parts, path, scaler)
        level(path)
    return ready


def build_cut(cut, out, ready):
    names, fades = CUTS[cut]
    assemble([ready[p] for p in names], fades, out)
    contact_sheet(out, out.with_name(f"{out.stem}-contact.png"))
    return check_cut(out)


def build(outs, parts, scaler):
    tmp = tempfile.TemporaryDirectory(prefix="reel-")
    ready = prepare(outs, parts, scaler, tmp.name)
    report = {cut: build_cut(cut, out, ready) for cut, out in outs.items()}
    tmp.cleanup()
    return report


def parse_args():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("reel_dir", type=Path, help="folder that holds src/")
    ap.add_argument("--slug", help="file name prefix (default: the parent folder name)")
    ap.add_argument("--only", choices=sorted(CUTS), action="append", help="1 cut; repeat for more (default: all 3)")
    ap.add_argument("--pixel-art", action="store_true", help="scale with nearest neighbour")
    ap.add_argument("--dry-run", action="store_true", help="check the parts and print the plan; write nothing")
    return ap.parse_args()


def require_tools():
    missing = [tool for tool in ("ffmpeg", "ffprobe") if not shutil.which(tool)]
    if missing:
        fail(f"not on PATH: {', '.join(missing)}", 2)


def main():
    args = parse_args()
    require_tools()
    reel_dir = args.reel_dir.resolve()
    slug = args.slug or reel_dir.parent.name
    outs = {cut: cut_path(reel_dir, slug, cut) for cut in args.only or CUTS}
    parts = find_parts(reel_dir / "src", outs)
    check_lengths(parts)
    if args.dry_run:
        report = {cut: plan_cut(cut, out, parts) for cut, out in outs.items()}
    else:
        report = build(outs, parts, "neighbor" if args.pixel_art else "lanczos")
    print(json.dumps(report, indent=2))
    return int(any(row.get("fails") for row in report.values()))


if __name__ == "__main__":
    sys.exit(main())
