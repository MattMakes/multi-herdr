# Issue triage 34: video scripts

## #461 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: A fixed 300 ms wait captures a page that still changes layout, and a bounded wait for 3 unchanged animation frames fixes this in about 15 lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/34.patch

Evidence: `openUrl` in `skills/video-capture/scripts/materials.mjs` calls `await pause(300)` after `document.fonts.ready` and image decoding. A test page that grows 1200 px over 60 animation frames after `load` showed the defect: `full-page.png` was 3234 px tall, so the capture took a frame in the middle of the layout change (`FAIL: full-page.png waits for 1200 px of late layout (height 3234)`).

Change: none on this branch. The patch holds the fix and its test:

- `LAYOUT_SETTLED` waits until `scrollWidth x scrollHeight` of the document is unchanged for 3 animation frames (`SETTLE_FRAMES`), with an upper bound of 5000 ms (`SETTLE_MAX_MS`). `openUrl` evaluates it in place of `pause(300)`.
- Test: self-test check `full-page.png waits for 1200 px of late layout`, with a `#late` element and a `requestAnimationFrame` script in `fixturePage`.
- `node skills/video-capture/scripts/materials.mjs --self-test`: without the fix, 18 of 19 checks pass. With the fix, 19 of 19 checks pass in 3 of 3 runs, at a height of 3934 px each time.

## #462 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: Both scripts hold the same constant 0.82 today, so a disagreement only occurs after a future edit, and a shared JSON file removes that risk in about 20 lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/34.patch

Evidence: `skills/video-qa/scripts/text_audit.mjs` sets `CAPTION_ZONE_Y = 0.82` and `skills/video-qa/scripts/qa_video.py` sets `CAPTION_ZONE_BOTTOM = 0.82`, with no link between the 2 values.

Change: none on this branch. The patch holds the fix and its test:

- New file `skills/video-qa/scripts/caption_zone.json` holds `{"top": 0.82}`. `text_audit.mjs` and `qa_video.py` read `top` from it.
- `qa_video.py` `stray_files` must also allow `.json`, or `qa_video.py --self-test` fails with `non-text files in skill`.
- Test: `text_audit.mjs` self-test `caption zone from caption_zone.json` (`testSharedCaptionZone`). It checks that a box 5 px below the edge gives `safe_zone` and a box 5 px above the edge gives no finding.
- With the patch: `text_audit.mjs --self-test` all passed, `qa_video.py --self-test` passed, and `cargo test -p horch-core --test video_pipeline_wave --locked` gave 13 passed, 0 failed.

## Outside my scope

- `skills/video-storyboard/scripts/check_timeline.py:59` sets a third copy, `CAPTION_ZONE_TOP = 0.82`. It is in another skill folder, so it cannot read `skills/video-qa/scripts/caption_zone.json` unless a skill reads a file of another skill.
- `skills/video-qa/scripts/text_audit.mjs` `APP_ZONE_X = 0.85` and `skills/video-qa/scripts/qa_video.py` `VERTICAL_UI_RIGHT = 0.85` repeat the app zone in the same way.
