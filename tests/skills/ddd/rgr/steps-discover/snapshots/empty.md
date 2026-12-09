# Event storm - project

_Step 2 (discover) - produced by `ddd-discover` - mode `?` - depth `standard` - ?_
_Inputs: _

> Rendered from `discover.json` by `ddd discover render`. The JSON is the chain: edit it (or re-run `/ddd-discover`) and re-render rather than editing this file by hand.

## How to read this board

| Sticky | Meaning |
|---|---|
| Domain event (orange) | A business fact that happened, past tense: *Order Placed*. The spine of the board. |
| Command (blue) | The decision or intent that caused an event, imperative: *Place Order*. Issued by an actor or a policy. |
| Actor (yellow) | A person, role or team issuing commands. |
| External system (pink) | A system outside our control that we call or that calls us (payment provider, courier). |
| Policy (lilac) | "Whenever *event* then *command*" - an automatic or manual reaction. Business rules live here. |
| Read model (green) | What the actor needs to see to decide on a command. |
| Hotspot (magenta; shown as [H1] next to the event) | A disagreement, unknown, risk or gap. A finding, not a failure. |
| Pivotal event (marked *(pivotal)*; bold border in the diagram) | Marks a phase change; a boundary candidate for ddd-decompose. |

## Summary

- **0 events** in **0 phases** (depth `standard` expects roughly 25-60); **0 pivotal**: none
- 0 commands, 0 policies, 0 read models, 0 actors, 0 external systems, 0 aggregate candidates
- 0 hotspots, 0 scenarios, 0 glossary terms, 0 assumptions, 0 open questions (0 blocking)

## Timeline

## Actors

| Actor | id | From understand |
|---|---|---|
| (none) | | |

## External systems

| System | id | Description |
|---|---|---|
| (none) | | |

## Commands

| Command | id | Actor | Produces | Description |
|---|---|---|---|---|

## Policies

| Policy | Whenever | Then | Kind |
|---|---|---|---|
| (none) | | | |

## Read models

| Read model | id | Informs | Used by |
|---|---|---|---|
| (none) | | | |

## Pivotal events

(none marked - decompose will struggle to find boundaries)

## Hotspots

| id | Kind | Near | Finding |
|---|---|---|---|
| (none) | | | |

## Scenarios

(none)

## Glossary seed (system-wide, context: null)

| Term | Definition | Avoid |
|---|---|---|
| (none) | | |

## Assumptions

(none)

## Open questions

(none)

## Notes for downstream

_Findings addressed to later steps (contract section 3). Only the JSON reaches them; this list is the human view._

(none)
