# Triage 30: hark fit and specs

Issues #448, #449, #450 and #451. The operator changed the scope during the task: no fix lands. The 2 spec typo fixes
are saved as a patch.

## #448 VALID

Evidence:

- `docs/specs/hark/fit.md:257` places S1 200 ms into the S5 bed, and A-12 (`docs/specs/hark/fit.md:272`) expects
  `t_on` within 3 ms of 0.2 s.
- `docs/specs/hark/fit-auto.md:169` (bed detection, step 2) searches onset frames 35 to 119 only, so an onset at
  200 ms is never found.
- `skills/hark/engine/tests/fit_pipeline/conftest.py:62` sets `BED_LEAD_S = 0.1`, and
  `skills/hark/engine/tests/fit_pipeline/test_engine.py:189` checks `t_on` against that lead.
- The 2 specs contradict each other. The test follows fit-auto.md.

Change: none.

Worth fixing: yes
Value: low
Effort: small
Reason: The recommended fix changes 2 lines of fit.md (S5 lead and A-12 target to 100 ms) to match the engine spec, because a longer onset window risks taking a sound's own lead-in as a bed (`docs/specs/hark/fit-auto.md:80`).

## #449 VALID

Evidence:

- A-13 (`docs/specs/hark/fit.md:273`) allows S1 to be modal, sines, or a hybrid with a modal or sines layer.
- `skills/hark/engine/tests/fit_pipeline/test_engine.py:204-206` also accepts a `gesture` whose `tones` layer is
  modal or sines.
- I did not measure which kind `auto.fit` picks for S1 today. One auto fit of S1 ran for more than 10 minutes, and
  I stopped it when the scope changed.

Change: none.

Worth fixing: yes
Value: low
Effort: small
Reason: The cheap fix adds the gesture-with-tonal-tones case to A-13 in fit.md, since a gesture with tonal tones meets the intent of a tonal choice. Changing `auto.kind_of` to forbid gesture would be a larger behavior change.

## #450 VALID

Evidence:

- F3 (`docs/specs/hark/listen-find.md:127-133`): win = clamp(3 / 6, 1, 5) = 1 s, hop = 0.5 s, starts 0, 0.5, 1,
  1.5, 2, so 5 windows.
- FND-6 (`docs/specs/hark/listen-find.md:414`) says "With span 3 s: 1 window".
- `skills/hark/engine/tests/listen/test_find.py:122-123` asserts 5 windows and `grid[0] == (0.0, 1.0)`.

Change: none.

Worth fixing: yes
Value: medium
Effort: small
Reason: A 1-line spec correction removes a self-contradiction that would mislead a reimplementation.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/30.patch

## #451 VALID

Evidence:

- Check 10 (`docs/specs/hark/recipes-impacts.md:235-236`): 0.08478 + 7 x 0.0422 + 0.02 = 0.40018. The third term
  is 3.54 and the cap is 2, so M7 = 0.40018 s. The spec prints 0.39018 s.
- `skills/hark/engine/tests/recipes_impacts/test_tuned.py:41` asserts 0.40018.

Change: none.

Worth fixing: yes
Value: medium
Effort: small
Reason: A 1-line spec correction makes the printed value match its formula and the test.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/30.patch

## Outside my scope

- The patch holds the fixes of #450 and #451 only. Neither fix has a test that fails without it: both are spec text,
  and the existing tests `test_fnd_6_windows_cover_everything` and `test_8_10_mallet_gate` already assert the formula
  values.
- `uv run` in `skills/hark/engine` creates an untracked `uv.lock` and `hark.egg-info/`. `git status` shows both,
  so no `.gitignore` rule covers them.
