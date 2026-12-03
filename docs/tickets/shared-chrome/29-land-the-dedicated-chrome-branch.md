# 29: Land the commits of task T-52

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p ui-prop-tester --test browser_context --test browser_endpoint --test browser_semaphore --test browser_settle && cargo test -p horch-core --test skills_catalog && node skills/video-capture/scripts/capture.mjs --self-test && node skills/video-capture/scripts/materials.mjs --self-test && node skills/video-qa/scripts/text_audit.mjs --self-test && python3 -m unittest skills/one-page-design/scripts/tests/test_starter_page.py && cargo fmt --all --check`

## Goal

Task T-52 is complete and committed, but its Check command named `pytest`, which this machine
does not have. The orchestrator wrote that command in error. Land the commits of T-52 with the
correct Check.

## Facts

- Branch `fleet/readable-branch-names-T52-ui-prop-tester-and-the-skill-scripts-use` holds the commits of T-52 on the run branch.
- The worker of T-52 reported each part of the Check as passed, with the `unittest` form.

## Steps

1. In your worktree, merge the run branch `fleet/readable-branch-names` if it moved. Then run
   `git merge fleet/readable-branch-names-T52-ui-prop-tester-and-the-skill-scripts-use`. Resolve a conflict only in a file that the 2 sides both changed, and keep both
   changes. Record each conflict.
2. Change no other code. Copy this ticket file from
   `/Users/matthewscott/repo/multi-herdr/docs/tickets/shared-chrome/29-land-the-dedicated-chrome-branch.md`
   into the same folder of your worktree and commit it unchanged.
3. Run the Check 1 time. Run `horch ledger complexity`. Run `horch ledger finish` in the
   foreground.

## Done when

- The Check passes and the commits of T-52 are on the run branch.
