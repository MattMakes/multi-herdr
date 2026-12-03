# Issue triage 32: pw scripts (#454, #455, #456, #457)

Run branch: `fleet/issue-triage`. All paths are relative to `skills/incremental-game-design/scripts/` unless they start
with another folder.

## #454 VALID-FIXED

Evidence: 4 hand copies were live on the run branch: `pw_players.py:48` and `pw_proof.py:103`
(`PURCHASE_RATE_MAX = 30`), `pw_design.py:43` and `pw_rebalance.py:41` (`GEN_VALUE` 0.5), `pw_proof.py:39` and
`pw_rebalance.py:44` (`DIFF_LIMIT = 0.20`), `pw_design.py:57` and `pw_timing.py:38` (`UNLOCK_SHARE` /
`STAGE_SHARE` 0.8). The fifth constant of the issue, `pw_rebalance.FACTOR_TOL = 0.2` (`pw_rebalance.py:53`), had
no reader: `grep -n FACTOR_TOL *.py` found only its definition. `pw_design.py:1491` reads `pw_proof.FACTOR_TOL`.

Change: no new module. Each copy now reads the module that it already imports, in the direction that has no import
cycle (the same form as `pw_proof.D_H = pw_players.HUMAN_DECISION`):

- `pw_proof.PURCHASE_RATE_MAX = pw_players.PURCHASE_RATE_MAX`
- `pw_rebalance` imports `pw_proof`: `DIFF_LIMIT = pw_proof.DIFF_LIMIT`. `pw_proof` imports no `pw_rebalance`,
  `pw_timing` or `pw_design`, so this adds no cycle.
- `pw_rebalance.FACTOR_TOL` is deleted (dead).
- `pw_design.GEN_VALUE = rb.GEN_VALUE` and `pw_design.UNLOCK_SHARE = pw_timing.STAGE_SHARE` (outside Own: 3 lines
  in `pw_design.py`). `pw_scaffold.py` still reads `pd.GEN_VALUE` and `pd.UNLOCK_SHARE` unchanged.

Tests: `scripts/incremental-game-design/tests/test_pw_shared_constants.py`
(`test_no_module_copies_a_literal`, `test_copies_read_the_owner`, `test_rebalance_keeps_no_factor_tolerance`,
`test_each_owner_holds_the_literal`). The first 3 fail before the fix.

## #455 VALID-FIXED

Evidence: `pw_proof.py:559` `idle_terms` sets `kappa` and `kappa_closed` to `None`, then returns on `OverflowError`.
`alpha = 1 / (1 - R) >= 1`, so the power overflows only when `V / T_X` is very large. The issue text is partly wrong:
no later step reads the `None` as "no idle share". PO6 and PO7 call `missing(x, ("kappa", ...))` and become "not
computed" (`status_of`, `pw_proof.py:2432`). The defect is the reason they print: "missing input: kappa (it needs T_X
and f)", which is false, because T_X and f are both known.

Change: `idle_terms` sets `x["kappa_overflow"] = True` on overflow. `missing` reports the key `kappa_overflow` in
place of `kappa` when that flag is set, and `INPUT_TEXT["kappa_overflow"]` names the cause: "kappa (alpha (V /
T_X)^(alpha - 1) overflows: T_X is far too short for the visit V)". A log-space shape was rejected: the value is
above the largest float, so a finite kappa would only move the overflow into `rho_open` and `solve_share`.

Tests: `scripts/incremental-game-design/tests/test_pw_proof_idle.py` (`test_overflow_names_its_cause` fails before
the fix; `test_finite_kappa_is_set` guards the normal path).

## #456 VALID-FIXED

Evidence: `pw_sheets.py:305` built `DASH_LULLS_LIVE` with `lull_formula("C14", "C13")`, the Tail gap row used
`-C13`, the Longest gap row used `C14`, and `dash_indicators` asserted `ind[8]` and `ind[9]`.

Change: `DASH_FIRST_ROW = 5` replaces the literal 5 and 4 of `sheet_dashboard`. `dash_indicators` computes the
row of 'Last beat' from the count of the rows before it, and passes the cell addresses to `dash_gaps(bk, last, tail)`
and `dash_spread(bk, tail)`. The assert and `DASH_LULLS_LIVE` are deleted.

Tests: `scripts/incremental-game-design/tests/test_pw_sheets_dashboard.py` (`test_refs_follow_the_default_order`,
`test_refs_follow_an_added_indicator`). Both fail before the fix.

## #457 VALID-FIXED

Evidence: `pw_timing.py:39` `REPAIR_ROUNDS = 0`, the loop in `fit` (`pw_timing.py:196`) and `repair_round` never
ran. `references/design-solver.md` records why it is off: every variant made PO5 fail in a test game.

Change: decision "remove". Deleted `REPAIR_ROUNDS`, the loop and `repair_round` from `pw_timing.py`, and the helpers
that only the repair used from `pw_rebalance.py`: `freeze_some`, `freeze_one`, `REPAIR_STEPS`, `content_slots`,
`repair_moves`, `content_list`, `content_id`, `is_content`, `element_window`, `worst_gap`, `move_into`, `try_move`
(about 100 lines). `limit_at`, `demo_floor`, `place_kind`, `r_window` and `is_unlock` stay: the placement uses them.
`references/design-solver.md` (outside Own, 3 lines) now says that the solver has no content repair. A revival is in
git history at the base of this change.

Tests: `scripts/incremental-game-design/tests/test_pw_timing_fit.py` (`test_fit_has_no_disabled_repair`,
`test_repair_helpers_are_gone`). Both fail before the fix. They are structural, because the removed path never ran.

## Verification

- New tests: `python3 -m unittest discover -s scripts/incremental-game-design/tests` before the fix: `Ran 10 tests,
  FAILED (failures=7, errors=1)`. After the fix: `Ran 10 tests, OK`.
- The scripts had no tests before this change. Regression: for both `assets/examples/ready-long-run` and
  `assets/examples/simulated-upkeep`, I ran `pw_design.py selection.json targets.json --content content.json --out
  --report --proof`, `pw_proof.py model.json --json`, and `progression_workbook.py model.json out.xlsx` (with
  openpyxl from `uv run --with openpyxl`), plus a dump of every workbook cell. All 20 outputs are byte-identical
  before and after the change. Exit codes are the same: 0 and 3 for the solver, 0 and 3 for the proof, 0 and 0 for
  the workbook.
- Check: `python3 scripts/comments/comment_lint.py check`: exit 0.

## Outside my scope

- The new test folder `scripts/incremental-game-design/tests` is not in `scripts/phase-gate.sh` or
  `.github/workflows/ci.yml`. Add `python3 -m unittest discover -s scripts/incremental-game-design/tests` there.
- `pw_proof.py` `rho_open` computes `(kappa * u) ** p` without an overflow guard. A finite but very large kappa
  (for example `1e200` with `p = 2`) raises `OverflowError` there; `solve_share` (`pw_proof.py`, the bisection)
  has the same unguarded power.
- `pw_proof.TX_TOLERANCE` and `pw_proof.FACTOR_TOL` are 2 names for 0.20 with different meanings (PO5 band and the
  L6 factor bound). They are not copies, so I kept both.
- The 2 bundled examples are 1 long run with no reset, so they do not run the timing fit of a reset game.
