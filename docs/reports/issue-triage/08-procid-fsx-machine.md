# Issue triage 08: procid, fsx, machine

## #383 VALID

Evidence: the macOS `imp::group_members` in `crates/horch-core/src/procid.rs` reads the group with `proc_listpgrppids` into a fixed buffer of 4096 pids (`const CAP: usize = 4096`). It truncates the result to `CAP`, so a larger group is cut without notice.

Proposed fix: add `imp::group_members_from(pgid, cap)` that doubles the buffer and calls `proc_listpgrppids` again while the call fills the buffer completely. `imp::group_members` calls it with 4096. Test `procid::tests::group_members_grows_past_a_full_buffer` starts at a buffer of 1 pid and expects this process and a child. The test fails with the current cut behavior.

Worth fixing: yes
Value: low
Effort: small
Reason: a horch process group never comes near 4096 members, but the fix is 15 lines with a test and removes a silent cut.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/08.patch

## #417 VALID

Evidence: `runtime::machine::host_name` in `crates/horch-core/src/runtime/machine.rs` reads `HORCH_HOSTNAME`, `COMPUTERNAME` and `HOSTNAME` with `std::env::var_os`. Its only test, `crates/horch-core/tests/r_runtime_skills_host_name.rs`, calls `std::env::set_var` and `remove_var` in a test binary of its own.

Proposed fix: add `host_name_from(env: &dyn EnvSource)`. `host_name()` calls it with `ProcessEnv`, so no caller changes. Move the test into `machine.rs` with `MapEnv` and delete `tests/r_runtime_skills_host_name.rs`.

Worth fixing: yes
Value: medium
Effort: small
Reason: the fix removes an unsafe environment edit in tests and 1 test binary, and it keeps the public `host_name()` the same.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/08.patch

## #423 VALID

Evidence: `fsx::ensure_private_dir` in `crates/horch-core/src/fsx.rs` calls `create_dir_all` and then `set_mode` on the leaf only. New parents get the default mode (`0o755` with umask `022`). `create_job_file` in `crates/horch/src/cmd/compact.rs` calls it on the compact root first as a workaround.

Proposed fix: collect the missing ancestors before `create_dir_all`, then set mode `0o700` on each, top first, and on the leaf. Remove the compact-root call and the unused `env` parameter of `create_job_file`. Test `fsx::tests::ensure_private_dir_makes_each_new_parent_private` fails with mode `0o755` on a new parent before the fix.

Worth fixing: yes
Value: medium
Effort: small
Reason: a caller that forgets the workaround leaves a world-readable parent of private state, and the fix puts the rule in 1 place.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/08.patch

## Outside my scope

- `crates/horch-core/src/harness/claude.rs:121` calls `ensure_private_dir` on `state_root/claude` before the leaf at line 122. After the #423 fix the first call is not necessary.
- `crates/horch-core/src/harness/pi.rs:28` has the same extra call before line 29.
- `crates/horch-core/src/harness/prime.rs:71` to `:73` can have the same pattern. I did not check if each parent is the parent of a later call.
- `crates/horch-core/src/fsx.rs:284` has a private `host_name()` that reads `gethostname` directly. It does not use `runtime::machine::host_name`, so `HORCH_HOSTNAME` does not change the host that `DirLock` records. This can be intended.
