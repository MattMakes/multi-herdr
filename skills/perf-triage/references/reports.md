# Reports

Pick the smallest report that fits the request.

| Type | When |
|------|------|
| Triage note | "Is it X?", a first look, or a handover to another person |
| RCA | a root cause was found and must be explained |
| Blameless postmortem | an outage or user-visible incident must be written up |

Rules for every type:

- Every claim cites the command that produced it and the relevant output.
- Dates and times are absolute, with a time zone (for example
  `2026-12-15 07:15 UTC`), never "this morning" or "yesterday".
- Numbers carry units. Show before and after values where a fix was
  applied.
- Keep each cleared resource in the write-up, next to its numbers.
- Gaps go under "Known unknowns", each with what is missing and why
  (no tool, no privilege, no data for the window).

## Triage note

```
Problem: <one sentence, with the number that is wrong>
Window: <start> to <end>, <time zone>
Host / scope: <host, VM or container, limits>

Suspect:
- <resource or state>: <numbers> (<command>)

Cleared:
- <resource>: <numbers> (<command>)

Not measured:
- <resource>: <reason>

Next step: <one action, read-only unless approved>
Known unknowns:
- <item>
```

## RCA

```
Summary: <2 to 3 sentences>

Causal chain:
1. Trigger: <event> - evidence: <command, output>
2. Mechanism: <what it did> - evidence: <command, output>
3. Symptom: <what users saw> - evidence: <command, output>

Rejected hypotheses:
- <hypothesis>, tested by <command>, rejected because <output>

Evidence table:
| Command | Ran at | What it showed |
|---------|--------|----------------|

Fix: <change>, approved by <who> at <time>
Verification: <metric> before <value> after <value> (<same command>)
Known unknowns:
- <item>
```

## Blameless postmortem

Sections, in order:

1. Summary: what happened, in a few lines.
2. Impact: who and what was affected, for how long, how much.
3. Detection: how the problem was noticed, and when.
4. Investigation timeline: absolute timestamps, one line per finding or
   action.
5. Evidence table: command, time, what it showed.
6. Root cause: the causal chain, with rejected hypotheses.
7. Resolution: what restored service, when, and the before and after
   numbers.
8. Follow-up actions: changes that prevent a repeat, each with an owner and
   a due date.
9. Known unknowns.

Write about systems and decisions, not about people. Do not name a team's
component as the cause unless the evidence table shows it.
