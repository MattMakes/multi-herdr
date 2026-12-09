# From H05 (cdp client) for H12 and others

[opus-hardening-42] NOTE: T-160 needs 3 changes outside my Own files.
- W05-F9 and W05-F10 (medium) are in scripts/skill-intake/run_recreate_tests.py. The runner must refuse a nonfinite or very large --timeout, and SIGTERM must reap the test process groups. I did not edit this file.
- web_observe.py, ObservedTab.start: call self.refuse_open_popups() after self._open() (W05-F3). The WebMock in test_web_observe.py must answer cdp.POPUP_PROBE with true. test_a_fixed_wait_takes_its_time must skip that first Runtime.evaluate.
- web_observe.py: read refusals from tab.recording()['blocked'] after the dispose reply. That counter survives a full event queue (W06-F5, W05 cross-unit question 1). Test: test_a_refusal_is_counted_when_the_event_queue_drops_its_event.
- skills/app-recreate/references/web-observation.md: session-check now exits 1 with chrome_refused on a Chrome with popup blocking off, and exits 1 with teardown when the dispose is not confirmed. chrome_state now also covers a FIFO state file and a parent folder that another user can change. browser stop now also ends a Chrome whose launcher died before the record.