# Closing report

Build the report from `experiment-loop.jsonl`, not from memory. Save it as
`ai_docs/research/<slug>/experiment.md`, and send its path and the RESULT line after
every ending, planned or not.

## Template

```text
RESULT: <one sentence that the evidence supports>
Ended because: <the exact limit, the interruption or the request>
Kept change: <path of best.patch with its files, or none>. The project files are at the restore point.

| # | Kind | Change and settings | Seed | Score | Decision | Reason |
|---|------|---------------------|------|-------|----------|--------|
(every record, baseline first)

Spread across settings: <lowest to highest, number of settings>
Spread across seeds:    <per repeated setting: scores and range>
Confidence:             <what the repeats support, and what they do not>
Gaps:                   <unreadable log lines, or none>
Hosted resource:        <none, or name and confirmed final state>
Spent:                  <attempts, time, money, each against its limit>
Restore folder:         <path>
```

## Rules

1. The table has as many rows as the log has lines. A crash gets a row with no score
   and its reason. An unreadable line gets a row marked `unreadable, line <n>`.
2. Do not base the RESULT line on the top score alone. Say what happened when it was
   repeated, or that it never was.
3. If each setting ran once, state that the data cannot tell a real gain from
   random variation.
4. If a repeat falls back near the other scores, call the high score unconfirmed.
5. If nothing beat the baseline, say that first.
6. Include no credential, and no output line that contains one.

## Worked example

Higher accuracy is better. The log holds a baseline and 6 records.

```text
RESULT: No clear improvement. One setting reached 0.79, but a second seed of the
same setting gave 0.72, close to the 0.71 baseline.

| # | Kind     | Change and settings | Seed | Score | Decision | Reason            |
|---|----------|---------------------|------|-------|----------|-------------------|
| 0 | baseline | none                | 1    | 0.71  | baseline |                   |
| 1 | attempt  | lr 0.01             | 1    | 0.70  | rejected | loses to 0.71     |
| 2 | attempt  | lr 0.003            | 1    | 0.72  | kept     | beats 0.71        |
| 3 | attempt  | dropout 0.2         | 1    | 0.71  | rejected | loses to 0.72     |
| 4 | attempt  | warmup 500          | 1    | 0.79  | kept     | beats 0.72        |
| 5 | attempt  | batch 256           | 1    | none  | failed   | out of memory     |
| 6 | repeat   | same as attempt 4   | 2    | 0.72  | repeat   | 0.79 did not hold |

Spread across settings: 0.70 to 0.79 over 5 scored settings, baseline included
Spread across seeds:    warmup 500: 0.72 and 0.79, a range of 0.07
Confidence:             The seed range is about as wide as the whole gain. Two
                        seeds of one setting are too few to call it an effect.
```
