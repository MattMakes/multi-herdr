# 14: Build the UI shell: chrome, filters, URL state and live updates

<!-- horch-ticket: 1 -->
**Persona:** primary `frontend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** feature
**Review:** light
**Check:** `node --test crates/horch/ui-tests/syntax.test.mjs crates/horch/ui-tests/shell.test.mjs && cargo test -p horch --locked -- ui_assets`
**Skills:** `design-system`, `ui-taste`, `tdd`
**Own:** `crates/horch/ui/index.html`, `crates/horch/ui/styles.css`, `crates/horch/ui/app.js`, `crates/horch/ui/api.js`, `crates/horch/ui/state.js`, `crates/horch/ui/dialogs.js`, `crates/horch/ui/live.js`, `crates/horch/ui-tests/shell.test.mjs`, `crates/horch/ui-tests/seed.mjs`
**Do not touch:** `crates/horch/ui/views/`, `crates/horch/ui/drawers/`, `crates/horch/ui/charts.js`, `crates/horch/ui/tables.js`, `crates/horch/ui/format.js`

Reference: `ai_docs/designs/telemetry-ui/mock-d.html`.
Spec: `docs/specs/telemetry-ui.md` (sections 6.2 CSP, 6.3 `/api/snapshot`,
`/api/stream`, 7.1, 7.2, 7.4 sheet behavior).

## Goal

The page has the full chrome of mockup D, and gives 6 views and 2 drawers 1
contract, so tickets 15 to 20 each edit only their own files.

## Steps

1. Port all of the mockup's CSS to `styles.css`, for every view, drawer and
   dialog, because view tickets cannot edit it. Add the parts that the mockup
   does not have: help modal, pagination row, top-plan chip, override banner,
   policy key-value table, inline form error. Add the color classes `c0` to
   `c20`. No inline style (the CSP drops it).
2. `api.js`: 1 function per route, `X-Horch-Token` on each POST from the meta
   tag, JSON error text, abort signals, and the SSE client with reconnect and
   the 3 pill states.
3. `state.js`: the filter state, the URL codec of section 7.2 item 3, the time
   ranges, the cross-filter actions. Pure functions, with tests.
4. `app.js`: masthead, nav, brush, filter bar, chips, keyboard shortcuts,
   tooltips, theme, delegated events on `data-*` attributes.
5. `dialogs.js`: right-edge drawer with back, backdrop, `Esc` and focus return;
   modal; toast with undo; help modal.
6. `live.js`: the live pane table and the in-place SSE cell updates of section
   7.2 item 6. Overview and Sessions both use it.
7. Use this contract, and make the app render a stub that has none of it:
   - view: `{id, title, load(ctx, signal), render(data, ctx), actions?, live?(ctx, root)}`;
   - drawer: `{load(id, ctx, signal), render(data, ctx), actions?}`;
   - `ctx`: `{api, state, snapshot, setFilter, openSession(id, back), openTeammate(name), openDialog(html), toast, refresh}`.
   `render` returns a string and reads no DOM, so Node can test each view.
   `actions` maps a `data-action` name to a function `(element, ctx)`.
8. Write `seed.mjs`: `node crates/horch/ui-tests/seed.mjs <dir>` fills an empty
   state directory with relative dates: 35 days of events, JSON session
   records, invocations with all 4 outcomes, quota, quota history, overrides.
   Later tickets use it for a live check.
9. Escape every value from the server with `esc`.

## Done when

- The Check passes. It covers the URL round trip, filter add and remove, brush
  limits, shortcut rules, SSE reconnect with a fake `EventSource`, and the
  in-place live update plan.
- With a browser: run the built horch on a seeded scratch `HORCH_STATE_DIR`,
  with `HORCH_LEDGER_DB` set to a scratch file and `HORCH_TELEMETRY_PORT=0`.
  The chrome works at 390, 768 and 1440 px in both themes, and the console has
  0 CSP errors. Without a browser, say so in the summary.
