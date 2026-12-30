# workspace

## Purpose

The `PaneHost` handle that hides the 2 pane hosts (`herdr`, and `hc` with `herdr-app`), the bounded runner for their CLI calls, and where panes go: spawn placement, layout, tiling and balancing.

## Ownership

- `host.rs`: `PaneHost`
- `herdr.rs`, `hc.rs`, `client.rs`: the 2 host clients
- `exec.rs`: the bounded CLI command runner
- `paneshell.rs`: the command line a pane runs, and `shell_word`, which quotes a value for a command line that horch prints
- `typed_line.rs`: how that command line gets into a new pane
- `place.rs`, `layout.rs`, `tile.rs`, `arrange.rs`, `balance.rs`: placement and layout
- `app_tree.rs`: the pure planner for the split tree of the Herdr app. `AppFleet` in `arrange.rs` reads and writes that tree through `hc.rs`
- The spec is `docs/specs/pane-host.md`. The herdr CLI reference is `herdr-docs/tui/cli-reference.md`. The `hc` and `herdr-app` command references are `herdr-docs/core/docs/commands.md` and `herdr-docs/app/docs/commands.md`

## Local Contracts

- The orchestrator is alone in its tab. Every worker is in a tab named `workers <N>`, with at most 6 workers in 2 rows and 3 columns. `tile.rs` is the only file that states the grid and the tab names ([ADR 0245](../../../../docs/adr/0245-workers-never-share-the-orchestrators-tab.md))
- On `hc`, `doc.set` writes the layout document only when a worker tab is uneven, only for a tab whose panes are all workers, and with the version of the read. The lock `app-layout` covers the placement, the repair and the 1 s wait after a write. An unknown field or type means no write. Never use `pane.resize`, `terminal.keep` or `pane.zoom`, and never show another tab ([ADR 0246](../../../../docs/adr/0246-worker-tabs-keep-an-even-grid-in-the-herdr-app.md))
- Both pane hosts sit behind one `PaneHost` handle. A new operation must work on both ([ADR 0003](../../../../docs/adr/0003-two-pane-hosts-behind-one-handle.md)). `crates/horch-e2e/tests/pane_host_contract.rs` runs 1 contract suite against `fake-herdr` and against `fake-hc` with `fake-herdr-app`
- A herdr or hc call runs in a contained process tree, so no descendant outlives the call ([ADR 0110](../../../../docs/adr/0110-herdr-and-hc-calls-run-in-a-contained-process-tree.md))
- A value reaches a herdr pane explicitly, never through an inherited environment. A pane does not inherit the environment of the `horch` that split it ([ADR 0014](../../../../docs/adr/0014-values-reach-a-herdr-pane-explicitly-not-through-inherited-environment.md))
- A pane command line drops `FORBIDDEN_ENV` before it runs ([ADR 0114](../../../../docs/adr/0114-pane-command-lines-drop-forbidden-env-before-they-run.md))
- Start a command in a new pane with `typed_line::run_in_new_pane`, never with `pane_run`: a terminal whose shell does not read yet cuts a line of 1024 bytes ([ADR 0272](../../../../docs/adr/0272-a-new-pane-gets-a-command-that-its-terminal-keeps.md))
- Text reaches a running agent only through `herdr agent prompt` ([ADR 0117](../../../../docs/adr/0117-text-reaches-a-running-agent-only-through-herdr-agent-prompt.md))
- The herdr wrapper targets herdr 0.6.1. Worker tabs and tiling need 0.8.2 ([ADR 0119](../../../../docs/adr/0119-horch-tile-rebuilds-each-worker-tab-from-live-panes-and-restores-the-operators-view.md))
- A pane is closed by its public herdr id ([ADR 0043](../../../../docs/adr/0043-horch-done-records-the-work-before-it-closes-its-own-pane.md))
- An hc call strips terminal identity and never starts a core ([ADR 0109](../../../../docs/adr/0109-hc-calls-strip-terminal-identity-and-never-start-a-core.md))
- Focus moves only by neighbour steps. Rearranging checks for a zoomed tab first. A resize loop re-plans from herdr's reply after every resize ([ADR 0111](../../../../docs/adr/0111-herdr-focus-moves-only-by-neighbour-steps.md), [ADR 0119](../../../../docs/adr/0119-horch-tile-rebuilds-each-worker-tab-from-live-panes-and-restores-the-operators-view.md), [ADR 0116](../../../../docs/adr/0116-worker-columns-are-equalised-to-absolute-targets-1-resize-at-a-time.md))
- `PaneHost::agent_focus` focuses a pane that hosts an agent by its id. Only the Jump button of the telemetry page calls it ([ADR 0210](../../../../docs/adr/0210-the-collector-focuses-a-pane-only-when-the-operator-clicks-jump.md))
- Tiling restores the operator's view ([ADR 0119](../../../../docs/adr/0119-horch-tile-rebuilds-each-worker-tab-from-live-panes-and-restores-the-operators-view.md))

The "Workspace and pane layout" section of `docs/adr/README.md` lists the other decisions (0108 to 0120, 0245, 0246 and 0272).

## Work Guidance

- Check a `herdr`, `hc` or `herdr-app` command against `herdr-docs/` before you call it
- After a herdr upgrade, run the smoke checks. They spend no tokens

## Verification

- `cargo test -p horch-core --test all r_workspace_arrange::`
- After `cargo build --workspace --bins`: `cargo test -p horch-e2e --test all pane_host_contract::`
- With a herdr server: `horch smoke messaging`, `horch smoke fleet`, `horch smoke tile`

## Child KEYS Index

- None
