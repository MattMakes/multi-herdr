# 08: Cap the Chrome processes of the ui-prop-tester tests at 3

<!-- horch-ticket: 1 -->
**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `cargo test -p ui-prop-tester --locked && cargo clippy -p ui-prop-tester --all-targets --locked -- -D warnings`
**Own:** `crates/ui-prop-tester/tests/`
**Do not touch:** `crates/ui-prop-tester/src/`, `crates/ui-prop-tester/Cargo.toml`, `Cargo.lock`

## Goal

`cargo test --workspace` starts at most 3 headless Chrome main processes at the same time. Today the test binary `browser_driver` starts about 30 at once, 1 per test thread. The fleet browser guard limit is 3. Several workers run `cargo test --workspace` at the same time on a shared machine.

## Facts you start with

- On 2026-12-04 the binary `browser_driver` (from `crates/ui-prop-tester/tests/browser_driver.rs`) had 30 Chrome main processes as children, all started in the same second. The profile dirs were `ui-prop-tester-profile-*` and `.tmp*`.
- `crates/ui-prop-tester/tests/support/mod.rs` line 218 has `ExternalChrome::launch`. Other tests start Chrome through the crate API, `crates/ui-prop-tester/src/browser/process.rs` `launch`.
- Other test files can start Chrome too. Search `crates/ui-prop-tester/tests/` for every place that starts a browser.

## Steps

1. Find every test path in `crates/ui-prop-tester/tests/` that starts a Chrome process, directly or through the crate API.
2. Write a counting gate in `crates/ui-prop-tester/tests/support/mod.rs`: a process-wide limit of 3 browsers, held for the life of each test's browser. Use `std::sync::Mutex` plus `Condvar`, or an equal std-only design. Add no new dependency.
3. Make each browser-starting test take a permit before it starts Chrome, and hold it until Chrome exits. A panic in a test must release its permit.
4. Do not use `--test-threads` in a config file or env as the fix. Do not change `src/`.
5. Prove the cap. While `cargo test -p ui-prop-tester --test browser_driver --locked` runs, sample `ps -Ao ppid,command` every 0.5 s. Count Chrome main processes (no `Helper` in the name) whose parent is the test binary. Record the maximum. It must be 3 or less.
6. Record the wall time of `cargo test -p ui-prop-tester --test browser_driver --locked` before and after. Give both in your DONE message.
7. Run the Check 2 times. Both runs must be green.

## Done when

The Check passes 2 times. The sampled maximum is 3 or less. The DONE message gives the maximum and both wall times.
