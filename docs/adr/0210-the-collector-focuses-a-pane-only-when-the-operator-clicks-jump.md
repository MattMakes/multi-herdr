# The collector focuses a pane only when the operator clicks Jump

The Agents view of the telemetry page lists every live pane by what it needs
from the operator, and each row has a Jump button. The button sends
`POST /api/focus` with the record id. The collector then calls
`PaneHost::agent_focus` (`crates/horch-core/src/workspace/host.rs`): on herdr
that is `herdr agent focus <pane id>`, on hc it is
`herdr-app do pane.focus {"terminal": <id>}`. This is the only call of the
collector that moves focus. It runs only for that request, which passes the
same `Host`, `Origin` and token checks as every other `POST`
(`crates/horch/src/cmd/telemetry/server/agents.rs`).

[ADR 0111](0111-herdr-focus-moves-only-by-neighbour-steps.md) holds for a pane
that hosts no agent: `herdr pane focus` still moves only by direction.
`herdr agent focus` takes the id of a pane that hosts a detected agent
(`herdr-docs/tui/cli-reference.md`), and every pane the Agents view lists hosts
one.

## Consequences

- `GET /api/agents` asks the pane host for 1 pane list per workspace that
  holds a live record. It reads `agent_status` from it: `blocked` puts the row
  under Needs input. Nothing is cached, so the page asks once per snapshot.
- Focus is 1 value per herdr session. Every client attached to that session
  jumps with the operator.
- herdr has no call that raises the terminal window and no link scheme. After
  a jump the operator still switches to the terminal. The toast of the page
  says so.
- The collector reaches only the herdr session it runs in. A record does not
  store its herdr session. A pane that the pane host does not list gets
  `reachable: false` and no button.
- Only a record of the live list can be focused. The pane id of an ended
  record can name another pane later.
- A herdr without `agent focus` answers an error. The route answers 502 with
  that error, and the page shows it.
- The page shows no text of a pane, because telemetry holds no content
  (TEL-11). An approval is answered in the pane.
- `fake-herdr` records every `focus` call as a violation except
  `agent focus`. `the_agents_route_lists_each_live_pane_and_the_focus_route_jumps_to_one`
  asserts that no focus call happens before the `POST` and exactly 1 after it.
