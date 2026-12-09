# fix-V05: second fix round of unit V05 (Chrome DevTools protocol client)

Tests are in `tests/skills/app-recreate/test_cdp_client.py`. Each `fixed` test failed on the base commit `57eb1496c`
(red run: 34 failures and 32 errors on the new tests, kept in the task transcript), except the rows marked "guard".
After the change: 109 of 109 tests pass on this host, with real Google Chrome and with `ps` available. No test skipped.

Code: `skills/skill-intake/scripts/intakelib/recreate/cdp.py`, `skills/skill-intake/scripts/intakelib/recreate/cmd_browser.py`.

## Contract changes that other units and the skill text must know

- `APP_RECREATE_CHROME` and the default search accept only a file whose resolved path is one of `cdp.TRUSTED_CHROMES`:
  `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`, `/opt/google/chrome/google-chrome`,
  `/opt/google/chrome/chrome`. The name check and the `PATH` search are gone. A link to a trusted path is accepted.
- The horch path checks the Chrome behind `horch browser endpoint`: the JSON must name `pid` and `profile`, the
  profile's `DevToolsActivePort` must name the same `ws_url`, and `ps` must show that pid running a trusted path with
  exactly 1 `--user-data-dir=<profile>` and no `disable-popup-blocking` switch. Else the code is `chrome_refused`
  (exit 1) and the shared Chrome keeps running. An explicit endpoint (`--endpoint`, `APP_RECREATE_CDP_ENDPOINT`) is
  not checked: it stays the operator's choice and the test seam.
- New error codes: `chrome_refused`, `chrome_identity` (ps cannot read a live process), `chrome_state` (state folder
  or file is shared or a link), `page_escaped` (an extra page opened in the tab's context).
- A timeout must be above 0 and at most `cdp.MAX_TIMEOUT` (3600 s).
- `Tab.recording()` drops `closed_pages` and adds `blocked` (count of refused document requests). `session-check`
  exits 2 with `origin_refused` when `blocked` is above 0 after the load.
- `Tab.navigate`, `Tab.evaluate`, `Tab.send` and `Tab.recording` raise `page_escaped` after any extra page in the
  context. The close of that page counts only after Chrome confirms it.
- `CdpError.message` holds the full remote text. The client does not cut it, because it does not know the declared
  secrets. A caller redacts first, then cuts.
- `cdp.canonical_origin(url)` returns the origin in the browser's `location.origin` form (compressed IPv6 in brackets,
  default port left out), or `None`.

## V05 findings

| ID | Result | Evidence |
| --- | --- | --- |
| V05-F1 | fixed | `EndpointTest.test_horch_reuses_only_the_installed_chrome`, `EndpointTest.test_horch_reuse_of_another_browser_is_refused_and_leaves_it_running` (a Chrome for Testing path, popup blocking off with 2 or 1 dashes, 2 profiles, no pid, a dead pid, another profile, no profile, another port). `_check_shared_chrome`, `_installed_command`. Limit: the check reads `argv[0]` from `ps`, so it stops an accidental reuse, not a local process that fakes its `argv[0]`. A horch endpoint with `pid: null` is refused. |
| V05-F2 | fixed | `ChromeNameTest.test_the_trusted_installs_are_the_google_chrome_install_paths`, `test_a_chrome_name_outside_the_trusted_installs_is_refused` (a shell script named `google-chrome` is refused), `test_a_trusted_path_that_links_to_another_program_is_refused`, `test_a_trusted_install_is_found_and_accepted_through_a_link`, `test_a_trusted_install_that_cannot_run_is_skipped`. A file mode check is not used: the installed Chrome on this host is mode 775, group admin. |
| V05-F3 | fixed | `NavigationTest.test_an_extra_page_fails_the_tab_after_a_confirmed_close`, `NavigationTest.test_a_close_without_confirmation_is_not_counted_as_closed` (error reply, `success: false`, no reply), `RealChromeTest.test_an_extra_page_in_the_context_fails_the_tab_and_is_closed`. Before requests: horch and standalone Chrome must run with popup blocking on (V05-F1 check; standalone flags have no switch to turn it off), and the tab refuses `Input.*` and `userGesture`. After: any extra page fails the tab, so no run passes with a page that the tab did not observe. An explicit endpoint gets the after check only. |
| V05-F4 | fixed | `LifecycleTest.test_an_uninspectable_chrome_keeps_its_record_and_runs_on` (ps denied, ps slower than the grace, ps empty). `_identity` uses `os.kill(pid, 0)` for existence and raises `chrome_identity` when the process lives and ps gives no line. Stop and launch keep the record and send no signal. |
| V05-F5 | fixed | `LifecycleTest.test_a_chrome_that_cannot_be_spawned_is_a_start_error`. Spawn is inside `_attempt`; its `OSError` becomes `chrome_start` and counts as 1 of the 3 attempts. The final error names the last cause. |
| V05-F6 | fixed | `LifecycleTest.test_an_interrupted_start_leaves_no_orphan_chrome` (SIGKILL of the launcher after the spawn, before the record). Before a new start, `_end_orphans` lists process-group leaders with `--user-data-dir=<this profile>` and ends each one with the same identity checks as stop. This covers the whole gap, including a death between `Popen` and any write. |
| V05-F7 | fixed | `CorrelationTest.test_the_event_queue_counts_wire_bytes_not_characters`, `IsolationTest.test_the_recording_keeps_a_url_byte_budget_across_drains`. The queue charges the frame bytes. Retained rows have a byte budget `MAX_REQUEST_BYTES` (8 MiB) in addition to `MAX_REQUESTS`. The observer's second history is open for the owner of `web_observe.py` (see below). |
| V05-F8 | fixed | `WebSocketTest.test_a_partial_first_header_has_a_time_limit`. The frame deadline starts after the first byte. An idle connection still has no deadline. |
| V05-F9 | fixed | `NavigationTest.test_a_full_event_queue_does_not_lose_the_load_signal`, `NavigationTest.test_a_lost_navigation_signal_is_a_navigation_error`. The session handler copies `Page.frameNavigated` and `Page.lifecycleEvent` to a separate bounded path (`MAX_SIGNALS` 4096). An overflow gives error `navigation` with "lost", not a timeout. Evidence still goes to the evidence queue. |
| V05-F10 | fixed | `EndpointTest.test_a_timeout_must_be_finite_and_above_zero` (1e10 and 3601), `CliTest.test_a_bad_timeout_is_a_usage_error_for_each_action` (`--timeout=1e10` exits 2, no traceback), `CorrelationTest.test_an_event_wait_accepts_a_timeout_above_the_thread_limit` (`Subscription.get(1e10)`). |
| V05-F11 | fixed | `LifecycleTest.test_a_shared_or_linked_state_folder_is_refused` (state folder link, mode 755, profile link), `LifecycleTest.test_a_link_in_the_state_folder_is_never_followed` (`chrome.log`, `start.lock`, the temporary record; `chrome.json` and `DevToolsActivePort` are guards). The state and profile folders must be this user's, mode 700, not links. Every state file opens with `O_NOFOLLOW`. Limit: the parent folders of the state folder are not checked. |
| V05-F12 | fixed | `NavigationTest.test_a_navigation_reply_needs_a_frame_and_a_text_loader` (6 replies). |
| V05-F13 | fixed | `WebSocketTest.test_http_lengths_and_header_sizes_fail_as_cdp_errors` cases "2 lengths" and "2 equal lengths". `_parse_head` refuses any repeated header. |
| V05-F14 | fixed | `ChromeInputsTest.test_an_outer_require_flag_does_not_reach_the_optional_case`. The old test failed with `APP_RECREATE_REQUIRE_CHROME=1` in a scratch worktree at the base. `set_up` removes both Chrome inputs that the case does not set. |

## First-review findings that V05 did not mark fixed

| ID | Result | Evidence |
| --- | --- | --- |
| R05-F1 | fixed | Same as V05-F1 and V05-F2. |
| R05-F2 | fixed | Same as V05-F3. |
| R05-F3 | fixed | Same as V05-F4. |
| R05-F6 | fixed (client side) | Same as V05-F7. |
| R05-F7 | fixed | Same as V05-F8. |
| R05-F8 | fixed | Same as V05-F3. |
| R05-F9 | fixed | V05 could not run the lifecycle cases in its sandbox. This pane runs them: `LifecycleTest` 13 of 13 pass, with `ps`. |
| R05-F10 | fixed | Same as V05-F5 and V05-F6. |
| R05-F11 | fixed | Same as V05-F10. |
| R05-F18 | fixed | Same as V05-F14. |

## Findings of other reports that name my files

| ID | Result | Evidence |
| --- | --- | --- |
| V06-F6 | fixed (client side), open (observer side) | `CliTest.test_session_check_fails_on_a_refusal_after_the_load`. `Tab._hold` stays the only responder; `recording()["blocked"]` counts each refusal. Open for the owner of `web_observe.py`: check `blocked` after the final collection, and remove `Guard`, whose `Fetch.*` sends `Tab.send` refuses. |
| V06-F11 | fixed (client side), open (observer side) | `IsolationTest.test_the_canonical_origin_has_the_browser_form`. Open for the owner of `web_observe.py`: seed with `cdp.canonical_origin(origin)`. |
| V06-F12 | fixed | `CorrelationTest.test_remote_diagnostics_reach_the_caller_uncut`. No cut in `_remote_error`, `Tab.navigate` and `Tab.evaluate`. This answers item 1 of the G06 requests. |

## Test quality items of V05

| Item | Result |
| --- | --- |
| `:401` checks the fixture length | fixed: the assertion is removed; the client checks stay. |
| `:961-963` can pass before a stray command arrives | fixed: a round trip with `tab.evaluate` comes before the command list check. |
| `:993-1008` close test never fails | fixed: V05-F3 tests, with denied and silent closes. |
| `:1048-1057` worker exit only | fixed: the test keeps the worker result and asserts a normal return. |
| `:1184-1192`, `:1250-1255` provenance | fixed: V05-F1 and V05-F2 tests. |
| `:1431-1439` stale endpoint at port 9 | fixed: the record names the reachable mock endpoint and an unrelated pid; the test asserts the new record pid. |
| `:1455-1461` cleanup without proof of the failed write | fixed: the test asserts "the Chrome record cannot be written" in the error. |
| `:1567-1576` and missing cases | fixed: the real-Chrome extra page test and the V05-F4, F7, F8, F9 tests. |

## Counts

Finding rows: 27 fixed (2 of them with an observer part open for the owner of `web_observe.py`), 0 not a defect,
0 open. Test quality items: 8 fixed. No `high` finding is open.
