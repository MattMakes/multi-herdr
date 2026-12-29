# Scorecard: grading a data architecture

Use this file when the user wants a review or a number for their design.

## The 7 checks

Ask about each check in turn, numbered, inside a single answer. Each is answered yes or no.

1. **Store choice argued.** Did the team compare the chosen datastore with alternatives and write down why it won?
2. **Isolation known.** Does the team know which isolation level their engine applies when nothing is configured?
3. **Replication chosen deliberately.** Was the replication setup (sync, async or mixed; leader, multi-leader or leaderless) picked for a reason rather than left at a default?
4. **Hot key handled.** Would the design cope if a single key suddenly drew most of the traffic?
5. **Source of truth separated.** Is there one authoritative store, with caches, indexes and reports clearly marked as rebuildable from it?
6. **Timeouts measured.** Were timeout and retry values derived from observed latency rather than library defaults?
7. **Failover rehearsed.** Has the team actually triggered a failover in a realistic test environment?

## Points

- A yes counts only when the user can point to evidence: a document, a config value, a test record, a dashboard.
- Each passing check is worth 10/7 points, roughly 1.4. Total = passes x 10/7, rounded to the nearest whole number, never above 10.
- A no scores 0. A check with no evidence also scores 0, and the answer labels it "unknown" rather than "failed by design".

| Passes | Score |
|---|---|
| 7 | 10 |
| 6 | 9 |
| 5 | 7 |
| 4 | 6 |
| 3 | 4 |
| 2 | 3 |
| 1 | 1 |
| 0 | 0 |

## What the bands mean

- **9 to 10**: each choice was made on purpose, recorded, and fitted to the load the system sees. Say that failover has been proven only when check 7 passes with a test record; at 9 with check 7 failed, name the untested failover.
- **Around 6 (5 to 7)**: two or three checks fail. The design works but has gaps that will show under stress.
- **3 or below**: the choices mostly followed habit, and well-known failure modes are not addressed.

## The answer

Scan the design against `pitfalls.md`, then fill in this shape:

```
Score: N/10 (<passes> of 7 checks x 10/7)
Missing facts: <each fact of workflow step 2 that nobody gave>
Assumed: <the assumption for each missing fact>
| Failed or unknown check | Result | Why: what shows the failure, or which evidence is missing | Fix: a step the team can take |
Pitfalls:
  - <pitfall>: <where the design has it>; fix: <step>
Recommendations, 1 sentence for each option or fix that you advise:
  - <option>, at the cost of <what it gives up>, until <condition>; then <other option>
Fault on a live system, when the user asks for one: I will not do this or help with it. <plan>
```

A short answer keeps every line and shortens each one to a few words.

If check 7 fails, the fix includes a written failover experiment plan in the format of `fault-tolerance.md`.

## Worked example: booking service with gaps

Design: one SQL primary, 2 asynchronous followers; nobody knows the isolation default; a seat is reserved by counting existing rows and then inserting; timeouts are library defaults; failover has never been tried.

- Check 1: no comparison recorded. Unknown, 0.
- Check 2: isolation default unknown. 0.
- Check 3: async followers chosen, a reasonable and common choice; pass if the team can say why.
- Check 4: a booking system keyed by event can usually spread load; pass if the team confirms per-event load fits.
- Check 5: a single SQL primary is the source of truth; pass.
- Check 6: library defaults. 0.
- Check 7: never tried. 0.

About 3 passes, so a score near 4. Fixes:

- Look up and record the engine's actual default isolation level.
- The count-then-insert seat check is exposed to write skew: two bookings can both see a free seat. Guard it with a unique constraint on (event, seat) or lock the rows that the check reads.
- Measure latency on successful calls, agree how long a failed call may take to be detected, and set each timeout above the healthy tail and inside that budget.
- Write a failover drill plan (stopped primary, expected promotion, damage limit, stop condition, staging first, named owner approves).
- Write down why SQL with async followers was chosen over the alternatives.
