# Triage 22: e2e timing tests (#421, #422)

## #421 INVALID

Evidence:

- `crates/horch-e2e/tests/fleet18_delivery_probe.rs:18` still sets `CONFIRM_FAULTS` to `delivery-probe-ms:30000,delivery-probe-call-ms:30000`. It is used by 3 tests that must see a probe confirm (`g61_doctor_confirms_executed_echo_and_cleans_up`, `g61_doctor_typing_failure_warns_without_failing_or_leaking_workspace`, `g61_fleet_confirms_only_after_orchestrator_runs_inbox`).
- These 3 tests do not test the budget. A probe that confirms ends at once, so the bound is only a ceiling for a hang.
- The budget is tested in the same file with small bounds: `g61_doctor_call_bound_follows_the_fault` (`delivery-probe-call-ms:300`, asserts "herdr did not answer within 300 ms") and `g61_fleet_without_ack_warns_and_keeps_probe_pending` (`delivery-probe-ms:100`).
- The production defaults are in `crates/horch/src/cmd/delivery_probe.rs:13` (5 s) and `:17`. No e2e test needs them at their real value, because each test sets the bound through `HORCH_FAULT`.
- Proposed fix 1 (derive from `DEADLINE`, `crates/horch-e2e/src/harness.rs:801`, 120 s) only replaces 30 s with 120 s. It makes a hang fail 4 times later and adds no check.
- Proposed fix 2 (cheap fake herdr calls) does not address the measured cost. `fake-herdr` is 1 process per call (`crates/horch-e2e/src/bin/fake-herdr.rs:28`), and the state file is 1 small JSON read and 1 write (`fake-herdr.rs:157`, `:164`). On this machine at load average 26 to 42, the first exec of a 3-line `sh` script took 9.8 s to 18.3 s (measured in #422 below). Process start, not state I/O, is the likely cost. A long-lived fake herdr changes the fake architecture and every fake scenario.

Reason: the issue describes no lost check, and each proposed fix costs more than it gives.

Change: none

## #422 VALID

Worth fixing: yes
Value: low
Effort: small
Reason: the test is `#[ignore]` and opt-in (`HORCH_LIVE_HC=1`), but its real flake cause is a cold first exec of the `herdr-app` stub inside the 15 s `pane_split` budget, and a 3-line warm call removes it.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/22.patch

Evidence:

- `crates/horch-e2e/tests/pane_host_contract.rs:359` still has `std::thread::sleep(Duration::from_millis(400))` after the root terminal is seeded in `hcb_14_contract_on_a_real_hc_core`.
- Measured with `HORCH_LIVE_HC=1 cargo test -p horch-e2e --test pane_host_contract hcb_14_contract_on_a_real_hc_core -- --include-ignored` at load average 18 to 42:
  - The login shell (`/bin/zsh -l`) printed its prompt after 792 ms, not 400 ms. So the fixed sleep is too short on a loaded machine.
  - The scenarios do not type into the root pane. They only split it and use `wait_for_visible` on the new panes. So an early start does not by itself break the test.
  - With the sleep replaced by a poll for a non-blank screen, the test failed 2 of 3 runs at `pane_split right: herdr did not answer inside the push budget`. The unchanged test passed 1 of 1 run. 1 run is not enough to prove the base is stable.
  - Cause of the failure: `HcHost::scoped` (`crates/horch-core/src/workspace/hc.rs:262`) gives `pane_split` 1 budget of 15 s for `herdr-app ls`, `hc get` and `hc run`. The first exec of the freshly written `herdr-app` stub script took 9.8 s, 10.2 s, 12.8 s and 18.3 s in 4 runs. When that exec is inside the budget, the split can run out of time.
  - With the stub warmed once with `horch_e2e::harness::warm` before the host is built, and the poll in place of the sleep, the test passed 3 of 3 runs. `pane_split` then took 117 ms, 388 ms and 751 ms.

Change: none on this branch (operator scope change).

Proposed fix (in the patch, 16 changed lines in `crates/horch-e2e/tests/pane_host_contract.rs`):

- Warm `wrapper_app` with `harness::warm(... --version)` right after it is written, outside the host budget.
- Replace the 400 ms sleep with `wait_for_screen(&host, &root_term, "a shell prompt", |text| !text.trim().is_empty())`, bounded at 10 s.
- `wait_for_visible` becomes a 1-line call of the new `wait_for_screen` helper.

Risk: low. The test is opt-in. A shell that prints nothing in 10 s now fails with the last screen in the message.

## Outside my scope

- `crates/horch-e2e/tests/relay_first_delivery.rs:183` sets the same `delivery-probe-ms:30000,delivery-probe-call-ms:30000` bounds as #421. The same verdict applies.
- `crates/horch-core/src/workspace/hc.rs:262`: `scoped()` spends 1 timeout budget across 3 child processes in `pane_split` (`hc.rs:674`). Under heavy load, a cold exec of `herdr-app` can use most of it. Production can see the same with a new `herdr-app` binary.
