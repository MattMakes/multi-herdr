# Templates and trust scale

Replace each `<...>` part. Remove a section marked optional when it does not apply.

## Trust scale

Rate the main claim of the source, not the fame of its author.

| Rating | Give it when |
|---|---|
| High | The method is described, it fits the claim, the sample or test is adequate, and no serious limit affects the claim. |
| Medium | The evidence is real but has a gap that matters: a small sample, a narrow setting, an old date, or a method that is only partly described. |
| Low | The claim rests on opinion, marketing, a single anecdote or an unnamed method, or the source contradicts itself. |

- An interested party, such as a vendor that tests its own product, gets at most
  medium unless someone independent reached the same result.
- If you read only an abstract or an extract, say so and rate at most medium.
- When you hesitate between 2 ratings, choose the lower one and give the reason.

## Plan

```markdown
# Plan: <question>

- Label: <label>
- Report: outputs/<label>.md
- Web access: <yes, for ... | no>
- Helpers proposed: <0 | number and task of each>

## Sources

1. <title, link or path> (<given | proposed>)
2. <title, link or path> (<given | proposed>)

Suggested additions, not included until approved: <none | list>

## Criteria

- <what each source is judged on, for example method, sample, date, independence>

## Report layout

Matrix, agreement, conflict, open points, Sources.
Optional: <measurements table | diagram | none>
```

## Report

```markdown
# <question>

<Main finding in 2 to 4 sentences, with links and the level of doubt.>

## Matrix

| Source | Main claim | Kind of evidence | Limits | Trust |
|---|---|---|---|---|
| [<short title>](<link>), <year> | <claim> | <kind> | <limits> | <High, Medium or Low>: <reason> |

## Measurements (optional)

| Source | Quantity | Value | Unit | Conditions |
|---|---|---|---|---|
| [<short title>](<link>) | <what was measured> | <value> | <unit> | <load, sample, date, setup> |

<Which rows can be compared directly, and which cannot.>

## Design (optional)

<Mermaid diagram with a link to the source of each part, or prose.>

## Where the sources agree

- <point> ([<source>](<link>), [<source>](<link>))

## Where they conflict

- <point>: [<source>](<link>) reports <x>. [<source>](<link>) reports <y>. <Likely cause, or "The sources do not explain the difference.">

## What stays open

- <point>, and the evidence that would decide it

## Sources not read (optional)

- <title or link>: <what happened when you opened it>

## Sources

1. [<full title>](<direct link or path>), <author or publisher>, <date>
```

## Mermaid example

Use this form only for a design that the sources describe.

```mermaid
flowchart LR
  producer[Producer] --> log[Append-only log]
  log --> consumer[Consumer]
```

Below the diagram, name the source of each box and each arrow.
