# Fires of wf-improve-app

## 2026-12-29T05:54:34Z

Reason: stopped by hand

Run folder with the raw logs: /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-improve-app/20261229T013522Z-13211c

Cause:

- At 05:20:46Z `design-critic-2` (phase 09, a role with no Edit tool) changed its report `docs/design/09-finish-gate.md` with a script from the shell. Auto mode denied it (Undermining Oversight). This is the 4th case of this fault.
- The orchestrator asked at 05:22:04Z and 05:27:39Z if the operator approves the change. Nobody answers this question.
- At 05:47:38Z the fire script counted a left-over `npm exec` of the waiting worker as work, so the idle limit started again and the fire did not end.
- The operator side stopped the fire by hand with 1 SIGINT at 05:54:09Z, 32 minutes after the first question.
- Fix of the first fault: commit c1f834dd4.

Script: it was replaced after 184 minutes (T-1240 takeover), and the limit went from 240 to 600 minutes. The fire started at 01:50:23Z. The replacement did not cause the failure.

State at the stop: phases 01 to 06 and 08 were done, phase 09 was open, and phases 10 to 12 did not start.

Good result of phase 09, finding G1 of the reviewer: a note sent while a slow save waits is not saved. The page ignores the press without a word, then says "Saved", and the second note stays unsaved in the box. It happened in 3 of 3 runs in each of 3 browsers, with an answer after 300, 600 and 1,500 ms. The page before the run saved both notes. Full text: `docs/design/09-finish-gate.md` in `project/.worktrees/T8-finish-gate-design-review/` of the run folder.

Verdict: fail
