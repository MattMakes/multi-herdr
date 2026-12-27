# Templates

Replace each `<...>`. If a section has nothing to say, keep its heading and
write "None", with the reason.

## Main report: `outputs/<slug>.md`

```markdown
# <Title>

Date: <YYYY-MM-DD, or "unknown">

## Overview
<The answer in a few sentences, and how sure you are.>

## Strongest findings
- <Finding> [<label>] (<title>, <date>, <URL or identifier>)

## Conflicts and gaps
- <Sources that disagree, and what evidence could not be found>
- <Each blocked check, and the fault that caused it>
- <Each experiment that was not run>

## Open questions
- <What stays undecided>

## Next steps
- <What to read, ask or measure>

## Sources
1. <Title>, <date>, <URL or identifier>
```

`<label>` is `verified`, `inferred`, `unverified` or `blocked`.

Put number comparisons in a table, with a source for each row. Add a diagram or
an equation only if it explains something faster than prose does.

## Companion record: `outputs/<slug>.provenance.md`

```markdown
# Provenance: <slug>

- Report: <path>
- Date: <YYYY-MM-DD, or "unknown">
- Sources used: <count>
- Sources set aside: <count>, because <reasons>
- Helpers: <count>

| Check | Covered | Method | Result |
|---|---|---|---|
| <name> | <claims or files> | <how> | <pass, fail or blocked> |

## Faults
- <Tool or site, what happened, which claims it affects>
```

Count sources from your notes, not from memory. List failed and blocked checks
too.

## Plan: `notes/<slug>-plan.md`

```markdown
# Plan: <slug>

Question: <one sentence>

| Task | Owner | State | Output file |
|---|---|---|---|
| <task> | <you or a helper> | <todo, doing, done, dropped, merged> | <path> |

## Checks
- <Check>: <outcome, or "pending">

## Decisions
- <YYYY-MM-DD>: <question sent, and the answer>
```

For a dropped or merged task, add the reason, or name the task that took it in.
