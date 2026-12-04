# 28: Land the 3 fold-in commits of pull request 476

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_context --test browser_settle && cargo test -p horch-core --test browser_guard --test skills_catalog --test architecture_doc && node skills/video-capture/scripts/capture.mjs --self-test && node skills/video-qa/scripts/text_audit.mjs --self-test && python3 -m pytest -q skills/one-page-design/scripts/tests/test_starter_page.py && cargo fmt --all --check`

## Goal

Task T-49 applied 3 commits of pull request 476 and was stopped before its finish, because it
ran alone and blocked the run. Land its commits.

## Facts

- Branch `fleet/readable-branch-names-T49-fold-the-shared-chrome-fixes-of-pull-req` holds 4
  commits on the run branch: `91e860a4`, `ac660194`, `0b208c08` (the 3 fixes) and `033f7ee3`
  (ticket 23).
- The whole-run gate runs after this task. This task runs only the Check above.

## Steps

1. In your worktree run
   `git merge --ff-only fleet/readable-branch-names-T49-fold-the-shared-chrome-fixes-of-pull-req`.
   If the fast-forward fails, merge the run branch first, then merge that branch.
2. Change no code. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/28-land-the-fold-in-branch.md`
   into the same folder of your worktree and commit it unchanged.
3. Run the Check 1 time. Run `horch ledger finish` in the foreground.

## Done when

- The Check passes and the 3 fixes are on the run branch.
