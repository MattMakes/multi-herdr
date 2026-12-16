# 12: Build the Journal view of the telemetry web page

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `node --test crates/horch/ui-tests/*.test.mjs && cargo test -p horch --bin horch -- telemetry::server::assets::`
**Skills:** `tdd`, `design-system`
**Own:** `crates/horch/ui/views/journal.js`, `crates/horch/ui/app.js`, `crates/horch/ui/api.js`, `crates/horch/ui/index.html`, `crates/horch/ui/styles.css`, `crates/horch/src/cmd/telemetry/server/assets.rs`, `crates/horch/ui-tests/journal.test.mjs`, `crates/horch/ui-tests/shell.test.mjs`

Spec: `docs/specs/work-journal.md` (Implementation Decision 7 "Telemetry Web UI", User Stories 7 to 11 and 24 to 28, Testing Decisions item 7).

## Goal

The top navigation reads `Overview`, `Journal`, `Pools`, `Teammates`, `Sessions`, `Explore`,
`System`. The Journal view shows 1 day from `/api/journal`, follows the Project filter, and
updates on each SSE snapshot.

## Steps

1. Write `crates/horch/ui-tests/journal.test.mjs` first.
2. Add `views/journal.js`, register it in `app.js`, `index.html` and the asset table of
   `assets.rs`, and add the `/api/journal` call to `api.js`.
3. Draw: the day bar (`<`, date input, `Today`, `>`); the summary strip (in flight, completed
   tasks, operator sessions); **In Flight** cards with elapsed time, last-hook age, last tool
   badge and the 1-line progress or prompt; **Fleet Runs** cards with task rows; **Operator
   Sessions** with harness badge, project, times, session id, summary, and a mark for a
   fallback or pending summary. A missing hook field shows `-`. An open entry shows `in flight`.
4. A click on a task row or a session opens the existing Session drawer.
5. Keep to the CSP: no inline style, no inline handler, no comment (`syntax.test.mjs`).
6. Tests: in flight, fleet runs, operator sessions, an empty day, the project filter, day
   navigation, the drawer link, and `<script>` in a summary comes out escaped. Update the
   navigation list in `shell.test.mjs`.

## Done when

The Check passes. `ui_assets_serve_every_file` passes.
