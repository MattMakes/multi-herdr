# Issue triage 34: video scripts

## #461 VALID-FIXED

Evidence: `openUrl` in `skills/video-capture/scripts/materials.mjs` called `await pause(300)` after `document.fonts.ready` and image decoding. A new self-test fixture grows 1200 px over 60 animation frames after `load`. Without the fix, `full-page.png` was 3234 px tall, so the capture took a frame in the middle of the layout change (`FAIL: full-page.png waits for 1200 px of late layout (height 3234)`).

Change:

- `skills/video-capture/scripts/materials.mjs:28`: `LAYOUT_SETTLED` waits until `scrollWidth x scrollHeight` of the document is unchanged for 3 animation frames (`SETTLE_FRAMES`), with an upper bound of 5000 ms (`SETTLE_MAX_MS`).
- `skills/video-capture/scripts/materials.mjs:661`: `openUrl` evaluates `LAYOUT_SETTLED` in place of `pause(300)`.
- Test: self-test check `full-page.png waits for 1200 px of late layout`, with a `#late` element and a `requestAnimationFrame` script in `fixturePage`.
- `pause` stays in use by `waitLoaded`.

Test command: `node skills/video-capture/scripts/materials.mjs --self-test`.

- Before the fix: 18 of 19 checks pass (the new check fails).
- After the fix: 19 of 19 checks pass, 3 runs out of 3, height 3934 px each time.

## #462 VALID-FIXED

Evidence: `skills/video-qa/scripts/text_audit.mjs` set `CAPTION_ZONE_Y = 0.82` and `skills/video-qa/scripts/qa_video.py:88` set `CAPTION_ZONE_BOTTOM = 0.82`, with no link between the 2 values.

Change:

- New file `skills/video-qa/scripts/caption_zone.json` holds `{"top": 0.82}`.
- `skills/video-qa/scripts/text_audit.mjs:22`: `CAPTION_ZONE_Y` reads `top` from `caption_zone.json`.
- `skills/video-qa/scripts/qa_video.py:88` (outside Own, 1 line): `CAPTION_ZONE_BOTTOM` reads `top` from `caption_zone.json`.
- `skills/video-qa/scripts/qa_video.py` `stray_files` (outside Own, 1 line): the skill self-test allowed only `.md .py .mjs .html` files. It now also allows `.json`, which is a text source.
- Test: `text_audit.mjs` self-test `caption zone from caption_zone.json` (`testSharedCaptionZone`). It reads `top` from the JSON file and checks that a box 5 px below the edge gives `safe_zone` and a box 5 px above the edge gives no finding.

Test commands:

- `node skills/video-qa/scripts/text_audit.mjs --self-test`: before the fix, `not ok - caption zone from caption_zone.json: ENOENT`. After the fix, `all passed`.
- `python3 skills/video-qa/scripts/qa_video.py --self-test`: `self test passed` after the fix. Before the `.json` allow, it failed with `non-text files in skill`.
- `cargo test -p horch-core --test video_pipeline_wave --locked`: 13 passed, 0 failed.
- `python3 scripts/comments/comment_lint.py check`: exit 0.

## Outside my scope

- `skills/video-storyboard/scripts/check_timeline.py:59` sets a third copy, `CAPTION_ZONE_TOP = 0.82`. It is in another skill folder, so it cannot read `skills/video-qa/scripts/caption_zone.json` unless a skill reads a file of another skill.
- `skills/video-qa/scripts/text_audit.mjs:23` `APP_ZONE_X = 0.85` and `skills/video-qa/scripts/qa_video.py:89` `VERTICAL_UI_RIGHT = 0.85` repeat the app zone in the same way. `caption_zone.json` can hold this value too.
