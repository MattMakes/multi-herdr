# Issue triage 27: godot-csharp-duplicates

## #425 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: Four copies of the C# project test can drift apart, and a parity test that runs the shell copies on the same fixtures as `csharp_project` catches drift without a change to any CLI contract.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/27.patch

Evidence:

- `crates/horch/src/cmd/doctor.rs:925` `csharp_project`: `config/features=` line with `"C#"`, or a `*.csproj` file at the top.
- `skills/godot-build-verify/scripts/godot-run.sh:10` `is_csharp`: the same test in bash.
- `skills/godot-build-verify/scripts/godot-check.sh:21` `is_csharp`: a fourth copy that the issue does not name.
- `skills/godot-build-verify/references/commands.md:11`: the same test as an `if` line.
- `skills/godot-project-context/references/context-scan.md:73`: a GDScript form of the same test.
- No test compares the copies. A mutation of `csharp_project` (drop the `config/features=` prefix check) passes every existing test.

Change: none on the branch. The patch adds 3 tests to `crates/horch/src/cmd/doctor.rs`: `godot_run_detects_csharp_like_doctor`, `godot_check_detects_csharp_like_doctor` and `commands_reference_detects_csharp_like_doctor`. Each test extracts the shell test from its file, runs it with bash on 5 fixture projects, and compares the result with `csharp_project`. With the mutation above, all 3 tests fail with "disagree on config/name=\"C#\"". Without the mutation, all 3 pass. The GDScript copy in `context-scan.md` needs a Godot engine to run, so the patch does not cover it.

## #441 VALID

Worth fixing: yes
Value: medium
Effort: small
Reason: The live check tests a copy of the skill's step 5 code, so a change to the skill does not reach the live check, and extraction at run time removes 54 copied lines.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/27.patch

Evidence:

- `scripts/godot/live_csharp.sh:81` to `:151`: heredocs for `PathService.cs`, `paths_user.gd` and `Hud.cs`.
- `skills/godot-language-choice/SKILL.md:116`, `:138` and `:160`: the 3 step 5 blocks. The heredocs equal these blocks plus marker lines.
- The issue says "only marker prints added". This is not exact: the `Hud.cs` heredoc also adds 2 statements (a lambda `Connect` and `Call("update", ...)`) that the `mixed-gd-signal-to-cs` and `mixed-untyped-array` steps need.

Change: none on the branch. The patch adds `scripts/godot/live_csharp_blocks.py`. It reads step 5 of `SKILL.md`, writes the 3 blocks as files, and inserts the extra lines after named anchor lines. It exits 1 when step 5 does not have the csharp, gdscript and csharp blocks, or when an anchor line is gone. The patch replaces the 3 heredocs in `live_csharp.sh` with 1 call to the helper. Before the replacement, the helper output was byte-for-byte equal to the 3 heredocs (`cmp`). The patch adds `scripts/godot/tests/test_live_csharp_blocks.py` with 6 tests. All 6 pass. The live check itself did not run: it needs Godot .NET.

## Outside my scope

- `skills/godot-build-verify/scripts/godot-run.sh:12` and `godot-check.sh:23`: `compgen -G '*.csproj'` also matches a directory named `*.csproj`. `csharp_project` at `crates/horch/src/cmd/doctor.rs:933` counts only files. The two disagree on that case.
- `skills/godot-build-verify/scripts/godot-check.sh:21`: a copy of `is_csharp` from `godot-run.sh:10`. Both scripts are in the same folder, and `godot-check.sh` already calls `godot-run.sh`.
