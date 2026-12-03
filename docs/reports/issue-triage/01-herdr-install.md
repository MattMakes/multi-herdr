# Issue triage 01: herdr-install

## #366 VALID-FIXED

Evidence: on the run branch, `crates/herdr-install/src/manifest.rs:53` held `#[allow(clippy::enum_variant_names)]` on `enum Os`, and the variant `MacOs` was in use at 11 places in `manifest.rs` and at `crates/herdr-install/src/main.rs:456`. `Os` derives no serde traits. The wire spellings come from string matches (`"macos" => Os::Macos`, `Os::Macos => "macos"`), so the rename changes no file format.

Change: `crates/herdr-install/src/manifest.rs` (variant renamed to `Macos`, `#[allow]` removed), `crates/herdr-install/src/main.rs` (1 line, the test `resolve_channel` call; outside Own). Test: the Check's `cargo clippy -p herdr-install --all-targets -- -D warnings`. With the old name and no `#[allow]`, clippy fails with `error: variant name ends with the enum's name`.

## #367 VALID-FIXED

Evidence: the test `prune_keeps_the_current_release_and_the_newest_others` in `crates/herdr-install/src/place.rs` called `std::thread::sleep(20 ms)` after each directory.

Change: `crates/herdr-install/src/place.rs`. The test now creates `v3`, `v2`, `v1` in that order and sets each mtime explicitly (3000 s, 2000 s, 1000 s after the epoch) with the new test helper `set_dir_mtime` (`File::set_modified`). Creation order is the reverse of mtime order, so the test proves that pruning sorts by mtime. Without the `set_dir_mtime` call, the test fails at `place.rs:425` ("newest other must survive"). The sleep is gone.

## #368 VALID-FIXED

Evidence: `crates/herdr-install/src/win.rs:1` held `#![cfg_attr(not(windows), allow(dead_code))]`.

Change: `crates/herdr-install/src/win.rs`. `prepend_path_entry`, `JunctionAction`, `plan_junction` and `inspect_junction_target` are now `#[cfg(any(windows, test))]`. The non-Windows `is_reparse_point` is now `#[cfg(all(not(windows), test))]`. The module-wide `allow(dead_code)` is removed. Test: the Check's clippy run. Without the gates and without the `allow`, `cargo clippy -p herdr-install --bins -- -D warnings` fails with 5 `never used` errors.

## Gotchas

- I could not compile for `x86_64-pc-windows-msvc` on this macOS host: dependencies fail to build without the MSVC toolchain. The CI job `build-windows` runs `cargo build --workspace`, which compiles the Windows path of `win.rs` but not the tests.
- `set_dir_mtime` opens the directory with `write(true)` on Windows only, because `SetFileInformationByHandle` needs write-attribute access there. No CI job runs the tests on Windows, so that branch is not exercised.

## Outside my scope

- `skills/hark/engine/hark/models/_common.py:25` spells the platform "MacOs" in a user-visible note. It is cosmetic only.
