# Issue triage 19: workspace balance and layout

## #412 VALID

Evidence: `balance::grid_orchestrator` (`crates/horch-core/src/workspace/balance.rs:46`) re-implements the orchestrator rule of `layout::pick_orchestrator` (`crates/horch-core/src/workspace/layout.rs:175`): the named pane, else the leftmost pane with `height >= area.height - 1`. `balance::is_full` (`balance.rs:58`) re-implements the full-height test of `layout::analyze_with` (`layout.rs:123`). The 2 copies agree today, so `horch balance` and `horch layout` show no difference yet. A change to one copy only makes balance equalise the wrong panes.

Change: none on this branch.

Worth fixing: yes
Value: low
Effort: small
Reason: the 2 rules agree today, so the fix only removes a duplicate that can drift, in about 50 changed lines with no behaviour change.
Patch: /Users/matthewscott/repo/multi-herdr/ai_docs/plans/issue-triage/patches/19.patch

The patch makes `layout::pick_orchestrator` take `&Layout` and be `pub(crate)`, adds `layout::full_height`, removes `balance::grid_orchestrator`, and adds the test `balance_excludes_the_pane_that_layout_names_orchestrator`. That test also passes on the old code, because the 2 rules agree today. The patch was not compiled or tested: the scope changed before the build finished.

## #413 INVALID

Evidence: the issue says `render_all` judges an overflow tab as a standalone grid, so a correctly filled overflow tab reads `ragged-bottom`. The state is not specific to overflow tabs, and it is not wrong:
- The fleet fill rule `tile::slots_for` (`crates/horch-core/src/workspace/tile.rs:48`) fills each column top, then bottom. A canonical tab with an odd worker count has 1 more top pane than bottom panes, and both rows span the full width (`tile::grid_fills`, `crates/horch-core/src/workspace/tile.rs:658`). So the last bottom pane spans a top boundary.
- Tab 1 with 3 workers has the same shape, and `analyze_with` (`crates/horch-core/src/workspace/layout.rs:109`) reports `ragged-bottom` for it too. It is a geometric fact about the tab, not a misjudgment of an overflow tab.
- For that state, `next_split` proposes RIGHT from the bottom pane that spans the boundary. That is the next slot of the fleet fill rule, so the suggested action is correct.
- The only consumer of `GridState` is the text renderer in `layout.rs`. No code reads the state alone: `grep -rn "GridState" crates` finds only `layout.rs`. `horch layout` prints the fleet verdict (`arrange::verdict`, `crates/horch-core/src/workspace/arrange.rs:679`) in the same tab header.

The proposed fix moves the fleet fill rule of `tile` into the per-tab geometric analysis. That couples 2 modules and changes the `horch layout` text for no consumer that reads the state alone. The cost is larger than the gain.

Change: none.

## Outside my scope

- `crates/horch-core/src/workspace/balance.rs:3` `TOLERANCE` and `crates/horch-core/src/workspace/tile.rs:12` `TOLERANCE` are 2 copies of the same divider tolerance (value 1).
- `crates/horch-core/src/workspace/tile.rs:616` `near` and `tile::orchestrator_edge` (`tile.rs:643`) use a third orchestrator test (leftmost and full height within `TOLERANCE`), different from `layout::pick_orchestrator`. `horch tile` validates a named orchestrator only, so it does not conflict today.
