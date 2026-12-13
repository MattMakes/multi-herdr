---
name: video-qa
description: "Use when a rendered video (render/master.mp4) must pass the final quality gate, or you need frames, a contact sheet or a crop from any video or capture - runs scripts/qa_video.py for 21 numeric render checks, draws phone inspection sheets and --phone-frames key frames, runs scripts/text_audit.mjs on each HTML scene, then scores the video blind on 8 axes and writes qa/critique-round-<N>.md with ranked fixes. Also ranks 2 masters blind into qa/ab-rank.md for an A/B test."
---

# Video QA: numeric gate and blind critic

`<skill-dir>` means the directory where this SKILL.md sits. Run every command from
the video project root (the folder that holds `timeline.json`).

## Do this first

```bash
python3 "<skill-dir>/scripts/frames.py" sheet clip.mp4 --count 12 --out /abs/sheet.png
python3 "<skill-dir>/scripts/frames.py" extract clip.mp4 --at 1.0,2.5 --out /abs/frames
```

Read 1 sheet before single frames. `frames.py` works with any video. The gate needs a video project.

## The gate

Part 1 is numeric: a failed check is a failed video. Part 2 is a blind visual review on 8 axes.
The video passes only when both parts pass.

Read `meta.format` in `timeline.json` first. It decides the chapter sampling of step 3, the axis 1 and axis 2 rules of step 4, and check 17 (`short` only).

## Blind review rules

- Read only these inputs: `BRIEF.md`, `DIRECTION.md`, `STORYBOARD.md`,
  `timeline.json`, `render/`, `scenes/` and `qa/`.
- Do not read builder notes, chat history, commit messages or earlier
  `qa/critique-round-*.md` files. Each round is a fresh session.
- Do not edit project files. Write only to `qa/`.
- Judge what the video shows, not what the plan says it should show.
- Read `qa/accepted-exceptions.md` before scoring. Do not raise an accepted fix again.
- A round limit of 3 applies. After round 3 fails, report to the orchestrator. Do not start round 4.

## Step 1: run the numeric gate

```bash
python3 "<skill-dir>/scripts/qa_video.py" --video render/master.mp4 --timeline timeline.json
```

`--help` prints the optional flags. Add `--phone-frames qa/phone-frames` to write the hero frame and each scene's key-action frames at 360 px high, for the phone-size self-review of `references/rubric.md`. The probe folders are in
`<skill-dir>/references/render-checks.md`.

Each check has a `state`: `pass`, `fail` or `skip`. A skip means the check
does not apply (no loop, film too short). A check that applies but cannot run
is a `fail`: missing probes with HTML scenes, a missing or 0-sample raster
report when a scene draws an image or video, `files_scanned: 0`. The headline
reads `N pass / M skip / K fail`. `passed` is true only with 0 fails.

Exit codes: `0` no check fails, `1` at least 1 check fails, `2` the input
is bad. The gate
deletes the `--out` report first, and exit `2` writes `passed: false` with the
error. A DONE quotes the exit code, not only the JSON.

Self-test (35 s, temp folder): `qa_video.py --self-test`.

## Step 1b: run the text audit on each HTML scene

```bash
node "<skill-dir>/scripts/text_audit.mjs" \
  --scene scenes/<id>/index.html --out qa/text-audit-<id>.json
```

Run it for every scene folder that holds an `index.html`, in both formats. A plate or capture scene without HTML has no text audit.

It steps the scene every `0.1 s` in headless Chrome and fails text that is
too small at 360 px phone width, shown too short, overlapping, off the frame,
in the caption or app zone, or showing `NaN`, `undefined` or
`[object Object]`. Exit `1` means findings, `2` means no Chrome. Rules, flags and limits are in
`<skill-dir>/references/text-audit.md`.

## Step 2: read qa/render-check.json

The report has `passed` (bool), `checks` (1 object per check, each with
`passed` and its measured values), `errors` (list of `check`, `message`,
and `timestamp` when the defect has a time) and `warnings` (same form; a
warning does not fail the gate, but put it in the critique report).

The 21 checks and their limits are in `render-checks.md` too.

When check results fail, the review still runs. Put every numeric error in
the critique report with its timestamp and target file.

## Step 3: inspect the sheets

- `qa/contact-sheet-360p.png`: 1 tile every `0.5 s` (`2 fps`) of the whole
  video, `360 px` high, 6 tiles per row. Each tile shows its time
  (`MM:SS.mmm`) and scene ID in the top left corner.
- `qa/hook-strip.png`: 12 tiles at `4 fps` for `0.0-2.75 s`, same layout.
- `qa/phone-sheet-360w.png`: the contact sheet tiles at `360 px` wide, the
  width of a phone screen. Use it to judge text size and detail on a phone.

Read both images at full size. At `360 px` high, text that you cannot read is
too small for a phone. Use the hook strip for axis 1 and the contact sheet for
pacing, layout drift, safe zones and visual cohesion. For `long`, the contact
sheet must sample each chapter in `meta.chapters`. Name a chapter without tiles in the report.

To see 1 moment in detail, use `extract` (see above) or zoom 1 area:

```bash
python3 "<skill-dir>/scripts/frames.py" crop render/master.mp4 --at 12.5 --rect 400:200:80:60 --scale 4
```

- A sheet is at most 1568 px on the long side. A larger image is scaled down when you read it.
- `sheet` also takes images (`shots/*.png`). Each label is the file name.
- Without `--out`, files go to a new temp folder.
- Frames cannot show motion feel. Take close frames (`--at 2.0,2.033`) around the event.

## Step 4: score 8 axes

Give each axis an integer score from `1` to `5`. Read the anchors, the evidence and the
defect owners in `<skill-dir>/references/rubric.md` before you score.

Verdict rule. All 3 conditions must be true for `VERDICT: PASS`:

- `qa/render-check.json` has `passed: true`.
- The average of the 8 scores is `>= 4.0`.
- No axis scores below `3`.

Otherwise the verdict is `VERDICT: FAIL`. Read `meta.format` before you score. The axis 1 and axis 2 anchors in
`rubric.md` are `short` rules. For `long`, use these rules:

- Axis 1: judge whether the first `30 s` prove the title and the thumbnail.
- Axis 2: judge the chapter re-hooks and the pacing over the full runtime.
- Do not fail a `long` film for missing `short` rules: a cut every `2-3 s` or a hook before `1.5 s`.

## Step 5: write qa/critique-round-<N>.md

`<N>` is the round number that the orchestrator gives you (1, 2 or 3). Use the
template in `references/rubric.md`. Rank fixes by impact. Each line has this form:

```text
1. [BLOCKER|POLISH] [MM:SS.mmm] Scene <id>: <issue> -> <file>: <fix>
```

- `MM:SS.mmm` is the start of the defect. Use the tile label, the
  `timestamp` from `render-check.json`, or the frame that you extracted.
- The ordered-list number is the impact rank. Rank `1` has the highest impact.
- A failed numeric check, a text-audit finding (exit 1 of `text_audit.mjs`) and a false or unverified caption claim are `BLOCKER`.
- A music gap or dip at a cut is high impact. Rank it before visual polish.
- `<issue>` names what is wrong, with a number when there is one.
- `<file>` names the exact file that must change. Do not name a worker or seat.
- `<fix>` is 1 concrete action that can be done without asking.
- Write 1 line for each defect. Do not repeat an accepted exception.

Send the verdict line and the report path to the orchestrator. Stop after the
report. Do not fix the defects.

## A/B rank: qa/ab-rank.md

When the plan gives 2 masters, `render/ab/A.mp4` and `render/ab/B.mp4`, and asks for a rank, follow `references/rubric.md`, section "Ranking mode". Do not find out which direction made which master. Write `qa/ab-rank.md` with a `PREFERENCE:` line, and do not write a critique round.
