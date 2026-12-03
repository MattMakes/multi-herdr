# Triage 33: one-page-design and skill-intake scripts

Issues: #458, #459, #460. Base: `fleet/issue-triage`.

## #458 VALID

Evidence: `skills/one-page-design/scripts/check_page.py:24-28` defines `SURFACE_TAG`, `SURFACE_CLASS`, `NOTE_CLASS`, `SIZE_W` and `SIZE_H`. `skills/one-page-design/scripts/tests/test_starter_page.py:99` (`test_shared_names_are_defined`) checks these names against `assets/starter.html` and the `.note` class against `references/drawing-parts.md`. It does not check `SKILL.md`, which names `--sheet-w` and `--sheet-h` at `skills/one-page-design/SKILL.md:75`. A rename in `check_page.py` alone passes every test and leaves `SKILL.md` wrong. Generating the starter page and the parts from one source is more cost than value: the test already guards 2 of the 3 files.

Change: none on the branch. The patch adds 2 lines to `test_shared_names_are_defined` that assert each size name appears in backticks in `SKILL.md`. Mutation check: renaming `--sheet-w` to `--page-w` in `SKILL.md` made the test fail; the original text passes.

Worth fixing: yes
Value: low
Effort: small
Reason: A 2-line test change closes the only file that the drift test does not cover.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/33.patch

## #459 VALID

Evidence: `skills/one-page-design/scripts/check_page.py:133` sets `self.size = None` in `Page.__init__`. `rule_surface_and_size` (`check_page.py:238`) sets `page.size = at_root` at `check_page.py:248`. `rule_layers` and `rule_longest_side` read `page.size`. `RULES` at `check_page.py:373` must list `rule_surface_and_size` first. Without the patch, `rule_longest_side` on a fresh `Page` of a 48 x 16 in sheet returns no finding.

Change: none on the branch. The patch computes `self.size = root_size(self.css)` in `Page.__init__`, makes `rule_surface_and_size` read `page.size` and only report, and adds 2 tests in `skills/one-page-design/scripts/tests/test_check_page.py`: `test_longest_side_rule_runs_alone` and `test_layer_rule_runs_alone`. Both fail without the fix and pass with it (3 changed lines in `check_page.py`).

Worth fixing: yes
Value: medium
Effort: small
Reason: A 3-line change removes a hidden order dependency that makes 2 rules skip their checks without a sign.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/33.patch

## #460 VALID

Evidence: `skills/skill-intake/scripts/intakelib/targets.py:17-19` holds `SKILL_MD_MAX = 12 * 1024`, `FOLDER_MAX = 160 * 1024` and `LICENCE_PREFIXES`. `crates/horch-core/tests/skills_catalog.rs:345-346` holds `MAX_SKILL_MD_BYTES` and `MAX_SKILL_DIR_BYTES`, and `skills_catalog.rs:497` holds the same 4 prefixes. No test compares them: `grep -rn "MAX_SKILL_MD_BYTES" scripts/skill-intake/tests` finds nothing. The issue's proposed shared data file needs a change to the Rust catalog test and a data file that intake must also find in standalone mode, so a drift test is the cheaper fix.

Change: none on the branch. The patch adds `CatalogLimitsTest` (2 tests, 15 lines) to `scripts/skill-intake/tests/test_repo_rules.py`, outside Own. It reads `skills_catalog.rs` and asserts the 2 limits and the prefix list match `targets.py`. Mutation check: `SKILL_MD_MAX = 16 * 1024` and a 3-item prefix list made both tests fail; the original values pass.

Worth fixing: yes
Value: medium
Effort: small
Reason: A limit change in the Rust test now fails the intake suite instead of letting intake accept skills that the catalog rejects.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/33.patch

## Test runs

Before the change, on the base:

- `python3 -m unittest discover -s skills/one-page-design/scripts/tests -t skills/one-page-design/scripts`: 101 tests, OK.
- `cd scripts/skill-intake/tests && python3 -m unittest test_verify test_repo_rules`: 65 tests, OK.

With the patch applied:

- one-page-design suite: 103 tests, OK.
- `cd scripts/skill-intake/tests && python3 -m unittest test_verify test_repo_rules`: 67 tests, OK.
- The full intake suite (`python3 -m unittest discover -s .`) ran over 600 s and was stopped by the scope change. It has no result.

The patch applies to the base: `git apply --check` exits 0.

## Outside my scope

- The CI workflow `.github/workflows/ci.yml:30` runs only `scripts/comments/tests`. It does not run the one-page-design tests or the skill-intake tests, so the drift tests of #458 and #460 run only when someone runs them by hand.
