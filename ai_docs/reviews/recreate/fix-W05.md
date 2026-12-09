# Fix W05 · Third fix round of the Chrome DevTools Protocol client

Branch `fleet/recreate-T160-h05-correct-the-findings-of-the-third`. Files changed: `skills/skill-intake/scripts/intakelib/recreate/cdp.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_browser.py`, `tests/skills/app-recreate/test_cdp_client.py`. All tests named below are in `test_cdp_client.py`. The real Chrome tests ran in this pane and passed. `W13.md` has no row that names these files.

Counts: 21 fixed, 2 not a defect, 0 not reproduced, 0 known limit, 3 open (owner H12), 3 sent to another owner. W05-F3, R05-F2 and R05-F8 are fixed for the browser CLI, and their web observation part goes to H06. No `high` finding is open.

## New findings

| ID | Severity | Result | Evidence |
| --- | --- | --- | --- |
| W05-F1 | high | fixed | `cmd_browser._visit` reads the recording after `Target.disposeBrowserContext` replies. A refusal that arrives before the dispose reply is counted in the reader thread before the reply settles. An unconfirmed dispose fails with `teardown`, exit 1. Tests: `CliTest.test_session_check_fails_on_a_refusal_during_teardown`, `CliTest.test_session_check_fails_when_the_context_is_not_disposed`. Both failed before the fix (exit 0). |
| W05-F2 | medium | fixed | `cmd_browser._diagnostic` sends the error text through `redact.artifact`, cuts it to 400 characters and replaces each control character. The client still keeps the full text for callers that redact it. Test: `CliTest.test_browser_text_in_an_error_is_redacted_bounded_and_printable` (token after character 230, an OSC escape, 5000 extra characters). It failed before the fix. |
| W05-F3 | medium | fixed (browser CLI); web observation open | Reproduced first with real Chrome and `--disable-popup-blocking`: 5 of 5 runs sent `GET /elsewhere` to the other origin before the close. Page-level `Target.setAutoAttach` does not attach popups (tested). Browser-level auto-attach pauses the new targets of every worker in the shared Chrome, so I did not use it. Correction: `Tab.refuse_open_popups()` evaluates `window.open('about:blank') === null` in the new tab before any navigation and refuses with `chrome_refused` unless the value is `true`. `about:blank` sends no request. The browser CLI calls it. Tests: `RealChromeTest.test_a_chrome_that_lets_a_page_open_a_page_is_refused_before_any_request` (no hit on either fixture site), `CliTest.test_session_check_refuses_a_chrome_without_popup_blocking_before_it_navigates` (no `Page.navigate`). Open part: `web_observe.ObservedTab.start` must call it. Owner: H06 (`web_observe.py`, `test_web_observe.py`). The names `refuse_open_popups` and `POPUP_PROBE` stay stable. |
| W05-F4 | medium | fixed | `_Pages` counts a page as closed only on `Target.targetDestroyed` for that target. A close reply with an error or `success: false` counts as failed. An empty or `success: true` reply alone counts as not closed at the deadline. Test: `NavigationTest.test_a_close_without_confirmation_is_not_counted_as_closed` with the new cases `empty`, `acknowledged` and `other target` (all 3 failed before the fix). `test_an_extra_page_fails_the_tab_after_a_confirmed_close` now sends the destroy event. The real Chrome test `test_an_extra_page_in_the_context_fails_the_tab_and_is_closed` passes, so Chrome sends the event. |
| W05-F5 | medium | fixed | Orphan recovery accepts a group leader only when its whole command ends with the exact launch command (Chrome path, all flags, profile, `about:blank`). It checks this again on the identity read before it signals. `_ours` needs the profile flag as its own word. `stop_standalone(state_dir, chrome)` runs the same recovery when no record exists. `cmd_browser._stop` passes `cdp.find_chrome`. Tests: `LifecycleTest.test_orphan_recovery_never_signals_a_process_that_only_names_the_profile` (before the fix the launch signaled the unrelated group and failed with `chrome_stop`; signals are mocked), `LifecycleTest.test_stop_ends_a_chrome_whose_launcher_died_before_the_record`. |
| W05-F6 | medium | fixed | State files open through `_open_regular`: `O_NOFOLLOW` and `O_NONBLOCK`, then `fstat` must show a regular file. A FIFO log fails at once with `chrome_start`. A FIFO lock fails with `chrome_state` (before: a raw `OSError` 45). `_private_dir` refuses a state folder when an ancestor, on the given path or the resolved path, belongs to another user that is not root, or is world-writable without the sticky bit. Group-writable ancestors stay allowed, because a umask of 002 is common. Tests: `LifecycleTest.test_a_special_file_in_the_state_folder_is_refused_at_once` (before: the log case blocked more than 10 s), `LifecycleTest.test_a_state_folder_inside_a_folder_that_others_can_change_is_refused`. |
| W05-F7 | medium | fixed | `_Signals` keeps a tuple of kind, frame ID and loader ID, each at most 256 characters, and drops other lifecycle events. `next` refuses on loss before it returns a queued signal. `_LoadChain` needs a text loader ID. Tests: `NavigationTest.test_a_lost_signal_fails_the_navigation_even_after_a_matching_load` (returned success before the fix), `NavigationTest.test_a_signal_keeps_only_its_frame_and_loader`. |
| W05-F8 | medium | fixed | `_request_row` refuses a method that is not a non-empty HTTP token with a `protocol` error. Test: `NavigationTest.test_a_request_method_that_is_not_an_http_token_is_a_protocol_error` (`\ud800` raised `UnicodeEncodeError` before; a space, an empty method and a non-ASCII method passed before). |
| W05-F9 | medium | open | `scripts/skill-intake/run_recreate_tests.py` is not in the files of this task. The runner must refuse a nonfinite or unbounded `--timeout`. Owner: H12. |
| W05-F10 | medium | open | Same file. The runner must handle SIGTERM through the cancellation path and reap each test process group. Owner: H12. |

## Carried rows of the second review

| ID | Result | Evidence |
| --- | --- | --- |
| V05-F3 | fixed | See W05-F3 and W05-F4. |
| V05-F5 | fixed | `test_a_chrome_that_cannot_be_spawned_is_a_start_error` now asserts `START_ATTEMPTS` spawn calls. |
| V05-F6 | fixed | See W05-F5: stop has a recovery path and returns true for an unrecorded Chrome. |
| V05-F9 | fixed | See W05-F7. |
| V05-F11 | fixed | See W05-F6. A swap of an ancestor by the same user is outside the boundary, because that user can also edit the state folder directly. |
| R05-F2 | fixed (browser CLI); web observation open | See W05-F1 and W05-F3. |
| R05-F8 | fixed (browser CLI); web observation open | See W05-F3. |

## Test quality

| Item | Result | Evidence |
| --- | --- | --- |
| Close-lock test, 0.3 s sleep | fixed | `test_the_close_reply_waits_for_a_write_that_holds_the_socket` holds the write lock until a `ContendedLock` sees the reader wait for it. With the close wait set to 0 it failed 3 of 3 runs. With the real code it passed 3 of 3. |
| Event wait above the thread limit | fixed | `test_an_event_wait_accepts_a_timeout_above_the_thread_limit` sends the event only after the condition wait starts. With `wait(left)` it fails with `OverflowError`. |
| No CLI test for safe terminal output | fixed | See W05-F2. |
| Close test without target lifecycle | fixed | See W05-F4. |
| Load after the reply in the queue test | fixed | `test_a_full_event_queue_does_not_lose_the_load_signal` sends the load before the reply and asserts 2 dropped events. |
| Python executable in the reuse test | not a defect | The test checks agreement of the endpoint fields with the process command. Binary provenance is the job of `_from_install` and of the `ChromeNameTest` path tests. |
| Spawn retry count, stop before restart, unrelated command, special file, redirected ancestor | fixed | See V05-F5, W05-F5 and W05-F6. |
| Runner tests (`test_run_recreate_tests.py`) | open | Not in the files of this task. Owner: H12. |

## Other reports and cross-unit questions

| ID | Result | Evidence |
| --- | --- | --- |
| W06-F5 (part in `cdp.py`) | not a defect | `Tab._hold` counts each refusal in `_Recording.blocked` in the reader thread before the event queue can drop the event. Test: `NavigationTest.test_a_refusal_is_counted_when_the_event_queue_drops_its_event` (queue size 0, `blocked` is 1). `web_observe.py` must read `recording()["blocked"]` after the dispose reply. Owner: H06. The key `recording()["blocked"]` stays stable. |
| Cross-unit question 1 (teardown check in web capture) | sent | The same order as W05-F1 applies to `web_observe.py`. Owner: H06. |
| Skill reference text (`skills/app-recreate/references/web-observation.md`) | sent | New `chrome_refused` and `teardown` exits of `session-check`, the wider `chrome_state`, and orphan recovery in `browser stop`. Owner: H12. |
| Cross-unit question 2 (one error formatter) | sent | `cmd_browser._diagnostic` is the pattern. `cmd_web.py` is not in the files of this task. |

## New mechanisms

- `Tab.refuse_open_popups()` and `POPUP_PROBE`: a refusal. No other control holds a popup request without a pause of the targets of other workers.
- `_fixed_ancestors`: a refusal for a state folder that another user can replace.
- No new record, file format, lock or command. `stop_standalone` has an optional `chrome` argument.

## Gotcha

- `Target.disposeBrowserContext` still counts as confirmed on an empty reply. Chrome sends this reply after it closes the pages of the context, unlike `Target.closeTarget`, which replies before the target is gone.
