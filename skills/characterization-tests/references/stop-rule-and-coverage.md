# The stop rule and the coverage table

The input space of a function has no end, so characterization needs a rule to stop. The book gives the rule as a judgment: stop when the tests catch each mistake the planned change can make (WELC ch 13). An agent needs a rule it can check. This file makes the rule measurable and gives the format of the coverage table.

## The stop rule

You can stop when all 3 conditions are true:

1. **Executed.** Each line that the planned change edits runs in at least 1 test.
2. **Detected.** A deliberate break of each change point fails at least 1 test, at an assertion, for the reason you expect.
3. **Recorded.** Each use case and each ranked effect of `impact-map.md` has a row in the coverage table, with a test or a reason.

Conditions 1 and 2 are an Addition (not in the book). They replace "until you feel confident" with checks.

If you cannot meet the rule, do not make the change as planned. Make a smaller change first, or change the code in a different way. This part is from the book (WELC ch 13).

## Procedure

1. List the planned edits, 1 line each. Take them from the plan or from the change points of the map. Check: each edit names a file and a function.
2. For each edit, list the mistakes it can make. Use the list of likely mistakes below. Check: each edit has at least 1 mistake.
3. Prove condition 1. Use a coverage tool, or put a temporary fault in each changed branch (see `record-loop.md` section 7). Check: each changed line ran, or a test failed with the probe message.
4. Prove condition 2. For each mistake of step 2, make it on purpose in the production code. Run the tests. Read the failure. Revert. Check: a test failed at an assertion, about the behavior the mistake changed, and the diff of production files is empty after the revert.
5. For each mistake that no test caught, write a test with the record loop. Go back to step 4 for that mistake.
6. If a mistake stays uncaught after 3 honest attempts, mark it "not detected" in the table. Then make the planned change smaller so that it does not need that protection, or report the gap.
7. Write the coverage table. Check: every use case and every ranked effect of the map is a row.
8. Hand off. Give the change points and the tests to `mutation-testing` for proof with more mutations. Give the tests to `test-oracle-audit` to find assertions that are too weak to fail.

A crash is not a detection. A test that fails because the break made it panic somewhere else, time out or not compile proves nothing about the assertion. Count only assertion failures.

## Likely mistakes by kind of change

| Planned change | Mistakes to break on purpose |
|---|---|
| extract a function | a missed parameter replaced by a constant, a changed argument order, a lost side effect, a value read before instead of after a mutation |
| move code to another type or module | a call still reaches the old copy, the new copy reads a different field, an initialization order change |
| inline a variable or a call | a side effect that now runs more than once or not at all |
| change a type or a numeric precision | truncation, rounding, overflow, sign loss (see `record-loop.md` section 8) |
| reorder statements | a read before a write, an early return that now skips a side effect |
| replace a loop or a conditional | an off-by-one, an inverted condition, a missed `else`, an empty collection |
| replace a data structure | a lost order, a lost duplicate, a changed iteration order |
| change error handling | an error swallowed, a different variant or message, a panic instead of an error |
| change concurrency | an event order change, a lost completion signal |

## Worst code first (WELC ch 24)

When the task is not 1 change but "make this area safe to work in", choose where to start:

1. List the modules of the area with the most edits and the most bugs in recent history. Check: a list with a count per module, from version-control history or the bug tracker.
2. Start with the worst module that the planned work touches.
3. Grow tested areas outward from there.

The book gives this as a tactic for a team that feels overwhelmed. For a single change, the stop rule decides the scope, not this tactic.

## The coverage table

Write the table in the report or in the pull request. Use the ids of `impact-map.md` when the map has them.

```markdown
| Map id | Use case or effect | Rank | Test | Level | Break check | Status |
|---|---|---|---|---|---|---|
| U1 | `export --csv` writes the data file | high | `export_csv_writes_two_files` | golden master | removed the header line: test failed at the file diff | pinned |
| E3 | total is truncated, not rounded | high | `seven_items_at_ten_percent_truncates_to_12593` | unit | changed `trunc` to `round`: test failed, expected 12593 got 12594 | pinned |
| E4 | discount over 100 % gives 0 | medium | `suspicious_discount_over_100_percent_saturates_to_zero` | unit | removed the saturation: test failed | pinned, suspicious, reported |
| E5 | log line `exported N rows` | low | none | none | none | not pinned: no consumer reads it |
| E6 | wall time under the 30 s upstream timeout | medium | none | none | none | not pinned: no stable timing on this host; change made smaller |
```

Columns:

- **Map id.** The id in `impact-map.md`. Write `new` for an effect you found during characterization, and add it to the map.
- **Use case or effect.** 1 line.
- **Rank.** The rank from the map.
- **Test.** The exact test name, so a reader can run it.
- **Level.** unit, golden master, property, integration.
- **Break check.** The deliberate break you made and how the test failed. This column is the evidence of condition 2.
- **Status.** pinned; pinned, suspicious, reported; not pinned with the reason; not detected with the action taken.

Below the table, write:

1. The commands you ran, with their results.
2. The coverage evidence for condition 1: the tool output, or the probe runs.
3. Each suspicious behavior and who received the report.
4. Each source of nondeterminism and how you handled it (inject or scrub).
5. What you did not check, and why.

## When the plan changes

The stop rule is tied to the planned edits. When the plan changes, run the procedure again from step 1 for each new or changed edit. A test written for the old plan can pass without running the new change points.
