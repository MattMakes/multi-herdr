# 19: Make the frozen-frame gate pass a terminal plate with a static pause

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `python3 skills/video-capture/scripts/check_plate.py --self-test && node skills/video-capture/scripts/capture.mjs --self-test`
**Own:** `skills/video-capture/scripts/check_plate.py`
**Do not touch:** `skills/video-capture/scripts/capture.mjs`, `skills/video-qa/scripts/text_audit.mjs`

## Goal

`node skills/video-capture/scripts/capture.mjs --self-test` must exit 0 on the run branch. Today it
fails 1 check on each run: `term plate gate`. Task T-14 cannot finish until this check passes.

## Facts

- The failure is constant: `G5 frozen run starts at 0.833333 s ... (3 frames)`. It fails 3 of 3
  runs on the base branch.
- Commit `e64bf896` (2026-11-08) added gate G5 to `picture_checks` in
  `skills/video-capture/scripts/check_plate.py`. G5 fails a plate when the longest run of equal
  frames is more than 1 frame. The same commit added the app-engine plates, which have a sidecar
  file with the field `max_frozen_sec`.
- A terminal plate shows a static terminal during a cast pause and during the tail hold. Equal
  frames are correct there. The capture has no timing fault.
- `has_sidecar(path)` in the same file tells if a plate has a sidecar.

## Steps

1. Run the 2 commands of the Check. Record which checks fail before your change.
2. Write the failing test first: add 1 case to the self-test of `check_plate.py` for a plate with
   no sidecar and a frozen run of more than 1 frame. The case must want no G5 failure.
3. Apply G5 only to a plate that has a sidecar. A plate with no sidecar gets no G5 check. Keep G3
   for each plate.
4. Keep each self-test case that wants G5. If such a case has no sidecar, give it one.
5. Run the Check 1 time, in sequence, never 2 copies at once. Each self-test starts Chrome or
   ffmpeg.
6. Commit. Run `horch ledger finish` in the foreground.

## Out of scope

- Do not change `capture.mjs` or the term fixture. Task T-14 owns `capture.mjs`.
- Do not change the limit of G5 for plates with a sidecar. Do not use `max_frozen_sec` as a new
  limit.
- Add no code comments.

## Done when

- The Check passes.
- The done report gives the count of checks of each self-test, and states that the `term plate
  gate` check passes with no change to `capture.mjs`.
