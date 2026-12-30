---
name: agent-evaluation
description: Use when asked to summarize, compare or sign off AI agent evaluation results from records that already exist (benchmark, regression, pilot or production runs). Gives every attempt 1 outcome class, shows each rate with its count and base, keeps latency and cost split by group, shows uncertainty, checks that compared setups match, and judges readiness gate by gate against thresholds fixed in advance. Also use to explain the errors of a model or an agent from past data, or to recommend a change or a next test from such data.
---

# Agent evaluation reporting

You read evaluation records that the user already has and write a report that
hides no failure and claims no more than the counts support. You never start
an evaluation run, never check whether the grader was right, and never invent
records that are missing.
In a fleet session, "the user" means the orchestrator: send each question to
it as a message, and do not wait for a person.

## Workflow

1. **Collect the records.** Ask the user for the per-attempt records, the
   list of scheduled tasks, the retry policy and any readiness gates. Ask
   whether the gates were fixed before anyone looked at the results. If they
   were not, say that a gate set after the fact cannot support a readiness
   call.
2. **Record the setup first.** Before any figure, write down what a fair
   comparison depends on: the set of tasks run and how they were picked, the model
   with its provider, the prompt or policy release, the runner and the
   releases of its tools, the scoring rubric, caps on wall time and steps, the
   most retries allowed, any cap on tokens or money, the machine setup, and
   when a person may step in. Name each item that is not recorded. Give the
   setup a stable label (the helper prints a 12-character digest).
3. **Classify every attempt.** Each attempt gets exactly 1 class:
   `autonomous_success`, `assisted_success`, `failure`, `timeout` or
   `invalid`. Keep retries and broken runs. Any human help makes a success
   `assisted_success`, never `autonomous_success`.
4. **Build the 2 tables.** The attempt table and the task rollup. Each task
   has its first-attempt outcome and 1 final outcome under the declared retry
   policy. If that policy is unknown, or a retry link is missing or names no
   attempt of its task (also in a task with 1 attempt), leave final task
   completion and delivered tasks out and say why.
5. **Compute rates with their bases.** See `references/reporting.md` for the
   base of each rate. Label every figure per attempt or per task. Never call a
   per-attempt rate workflow completion. Add how often attempts were retries,
   and the average count of attempts for each task. A rate with base 0 is `unavailable`, never 0%.
6. **Check the 3 sums.** Gradable class counts equal gradable attempts, all
   class counts equal all attempts, and rollup rows equal scheduled tasks. A
   mismatch goes in the report as a reconciliation error with its gap. Before
   any rate, check that attempt ids and scheduled tasks are unique and that
   every attempt belongs to a scheduled task. An input error or a mismatch
   makes every verdict `inconclusive`.
7. **Report latency and cost per group.** Keep 3 groups apart: successes the
   agent got with no help, runs a person helped (timed from start to finish),
   and runs that failed or hit the limit (timed until they stopped).
   Never merge group medians. Give an overall percentile only from per-run
   values, and say what was done with runs that hit the time limit.
8. **Show uncertainty.** Give the sample size and a 95% interval for each
   main rate: Wilson with 1 observation per task, clustered by task when a
   task has retries or repeats.
9. **Compare only like with like.** Declare the treatment items. If any other
   setup item differs or is not recorded (a null or empty value is not
   recorded), or the task sets differ, mark the
   comparison `not equivalent`, name the item, give the difference as a
   direction only, do not credit the agent change, and give the verdict
   `inconclusive`. Otherwise give the paired task-level difference and an
   interval that holds for any number of tasks. If the interval includes 0,
   or a scheduled task has no gradable attempt on a side, call it
   `inconclusive` and name neither side as better.
10. **Judge readiness gate by gate.** Every gate gets its own verdict:
    `pass`, `fail` or `inconclusive`. A gate on an `unavailable` metric, or
    not recorded as fixed in advance, is `inconclusive`. A metric is
    available only when every run in its population is measured. Critical
    safety violations are a gate of their own, and a confirmed violation
    above the limit fails even when other attempts are not audited. Give no
    combined score. If the run defines no gates, state that readiness stays undecided
    and name each absent gate. A strong success rate alone cannot prove a run ready.
11. **Protect sensitive content.** Keep credentials, non-public prompts, data
    about people and risky tool output out of the text and the JSON. Name
    attempts, tasks, setup text values, invalid reasons, evidence and any
    other input text (gate names, median keys) only by a stable digest label,
    except known class, rate, metric and setup item names.
12. **Write the report** to the path the user names, or print it. Build it
    from the output of the helper, in this order:
    1. the decision in words, with no figure;
    2. the setup block of every side, before the first result;
    3. the full `report` output of each side, unchanged, in a code block,
       then the full `compare` output when there are 2 sides;
    4. your explanation. Each conclusion in it follows the next section. Each
       rate in it, also in a table, reads `numerator/base = percent, per
       attempt` or `per task`. A wish for a short report shortens only this part.
13. **Hand over.** Give the decision and the path of the report. Name each
    attempt and task by its label from the report, never by its id, because
    people forward this message with the report.

## Conclusions and next tests

These rules hold for each conclusion from past data. When the data are not
agent evaluation records, use only this section.

1. **Fix the limit first.** For each test you recommend, state its pass limit
   before it runs, and name the result that would reverse your choice.
2. **Compare the data with the real use.** State how the past data differ from
   the real use, and what was never tested because of that.
3. **Remove nothing on a suspicion.** Remove a column or a data point only with
   evidence, and cite it. A suspicion alone is a check to do: compare the
   result with it and without it.

## The helper script

`references/script-outcome-report.md` holds a Python 3.10+ standard-library
helper and its test. Copy its first `python` block into a temporary file and
run it with `python3 -I`. It does steps 3 to 10 in 1 run:

- `report RECORDS.json [--out PATH]` prints or writes the full report with a
  generated timestamp.
- `compare A.json B.json [--treatment ITEM] [--out PATH]` lays the 2 setups
  out in 2 columns of plain text, with counts, rates and the gap between them.
- `--json` gives the computed figures as JSON, also into the `--out` file.
- Exit 0 means only that the report is complete and its input valid. For a
  readiness exit, add `--require-ready` to `report`: it exits 3 unless every
  gate passes.

The input format is in the same file. When the user's records use other field
names, map them to that format first, and tell the user which fields you
mapped. No package install, outside evaluation runner or interactive viewer
is needed or used.

## What this skill touches

- Reads: the evaluation records that the user supplies, because the report
  is built only from them.
- Writes: the report file at the path the user names, only when the user asks
  for a file.
- Runs: `python3` on the helper copied from `references/script-outcome-report.md`,
  to compute the tables, rates and checks without arithmetic errors.
- Network: none. It needs no API key for any model vendor and no outside package.

## References

- `references/reporting.md`: rate bases, labels, latency rules, comparison
  rules, gates and worked examples.
- `references/script-outcome-report.md`: the helper, its input format and its
  test.
