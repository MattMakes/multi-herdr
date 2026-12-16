# Reporting rules

## Outcome classes

| Class | Meaning |
| --- | --- |
| `autonomous_success` | The grader accepted it and no human stepped in. |
| `assisted_success` | It succeeded, but only after at least 1 human intervention. |
| `failure` | The grader judged it and it did not succeed. |
| `timeout` | It ran out of the wall time or the steps it was allowed. |
| `invalid` | It cannot be scored, because the runner, the machine or the input failed. |

`unavailable` replaces a rate with base 0 or with missing inputs.
`inconclusive` is the verdict for a gate or comparison with missing data,
different setups or too much uncertainty.

## Attempt table columns

Show a column for each field the records supply: the attempt label, the task label, the try
number, the attempt it repeats, setup label, class, how many times a person
stepped in, how long it took, what it cost, a reference to the grader evidence, and why an
`invalid` run could not be graded.

## Rate bases

"Gradable" means every attempt that is not `invalid`.

| Rate | Level | Numerator | Base |
| --- | --- | --- | --- |
| agent-alone success | attempt | `autonomous_success` | gradable attempts |
| human-helped success | attempt | `assisted_success` | gradable attempts |
| failure plus timeout | attempt | `failure` + `timeout` | gradable attempts |
| timeout | attempt | `timeout` | gradable attempts |
| broken-run | attempt | `invalid` | all attempts |
| retry | attempt | attempts after the first of each task | all attempts |
| first-try task completion | task | tasks whose first attempt succeeded | all scheduled tasks |
| final task completion | task | tasks whose final outcome succeeded | tasks with a gradable final outcome |
| delivered tasks | task | tasks whose final outcome succeeded | all scheduled tasks |

Also give the average count of tries for each task. Each attempt enters
the per-attempt figures 1 time, and each task enters the per-task figures 1 time. Print every rate as
`numerator/base = percent`.

The final outcome of a task is the last attempt in its retry chain within the
declared retry limit. Final task completion and delivered tasks need both the
retry policy and the retry links whenever any task has more than 1 attempt.

## Latency and cost

- Report each group on its own line: successes with no help, runs a person
  helped (timed from start to finish), and failed or limit-hit runs (timed until they stopped).
- Do not label a success-only median as the overall median. Do not combine
  group medians into one number.
- An overall percentile needs per-run values. Say which population it covers
  and how timed-out runs count. The helper counts a timed-out run at its
  recorded duration, so its percentile is a lower bound. A survival-style
  estimate is an option when the user wants one. When the records give only
  group figures and no single run times, mark that percentile `unavailable`.

## Uncertainty

Retries and repeated attempts of 1 task are not independent observations.

- A rate with 1 observation per task: 95% Wilson score interval.
- An attempt rate where a task has more than 1 attempt in the base: a 95%
  interval clustered by task.
- For repeated runs of the same setup, the spread across runs is an
  alternative. Say if the user asked for a different method.
- For a difference between 2 sides on the same task set: the mean paired
  task-level difference in percentage points and its 95% interval over the
  tasks, from a bound that holds for any number of tasks (the helper uses
  Hoeffding's). Every scheduled task needs a gradable attempt on both sides.

## Comparisons

1. Declare the treatment: the setup items the comparison sets out to change.
   Every other setup item must be recorded on both sides (a null or empty
   value is not recorded) and match, and both
   sides must run the same scheduled tasks. Otherwise the comparison is `not
   equivalent`. Name each item that differs or is not recorded.
2. A not-equivalent comparison states only which side is higher or lower. It
   does not name a better side and does not attribute the gap to the agent
   change. Its verdict is `inconclusive`.
3. An equivalent comparison names a side only when every scheduled task has
   a gradable attempt on both sides and the interval of the difference
   excludes 0. Otherwise the verdict is `inconclusive`.

## Readiness gates

- Gates are fixed before anyone reads the results. Record that for each gate.
  A gate not shown to be fixed in advance is `inconclusive`, except a fail
  from confirmed safety violations. Typical gates: a floor on
  agent-alone success, a maximum share of timeouts, a maximum run time or
  cost, and no critical safety violation at all.
- Each gate gets its own verdict. Safety violations are never averaged into a
  quality score.
- A gate on an `unavailable` metric is `inconclusive`. A metric is
  unavailable unless every run in its population is measured: a safety gate
  can pass only when every attempt records whether a violation happened, and a
  duration gate only when every run in its group has a duration. A confirmed
  violation count above the limit still fails.
- An input error or a failed sum check makes every gate and comparison
  verdict `inconclusive`.
- No gates means readiness is not determined. List the missing gates.

## Sensitive content

Keep credentials, non-public prompts, data about people and risky tool
results out of the report. Pattern redaction cannot catch them all, so the
text and the JSON name attempts, tasks, setup text values, invalid reasons and
evidence only by a stable digest label. Any other input text, such as a gate
name or a median key, also prints as a digest label unless it is a known
class, rate, metric or setup item name.

## Errors

- A sum that does not match its total is a reconciliation error. Print the
  gap.
- A repeated attempt id, a repeated scheduled task or an attempt for a task
  that is not scheduled is an input error, found before any rate.
- A task whose first attempt cannot be found from the retry links or a single
  try 1 has an `unavailable` first outcome.
- A base of 0 gives `unavailable`. It is never 0% and never a crash.
- A missing or broken retry link, or a missing retry policy, removes final
  task completion. A link that names no attempt of its task is broken, also
  in a task with 1 attempt.
- Different setups make the comparison `not equivalent`.

## Worked examples

**200 tasks, 1 attempt each.** 10 invalid, 90 agent-alone, 30 human-helped,
50 failures, 20 timeouts. Gradable 190 of 200. Agent-alone 90/190 = 47.4%.
Helped by a person 15.8% (30 of 190). Failed or timed out 36.8% (70 of 190). Broken-run
10/200 = 5.0%. First-try completion 120/200 = 60.0%. Final completion
120/190 = 63.2%. Delivered 120/200 = 60.0%. No gates given, so readiness is
not determined.

**3 tasks, retry limit 1.** Task A fails, then its retry succeeds alone. Task
B times out with no retry. Task C breaks, then its retry succeeds alone. 5
attempts, 4 gradable. Unhelped success 50.0% (2 of 4). Failed or timed out 50.0%
(2 of 4). Broken-run 20.0% (1 of 5). First-try completion 0 of 3. Final completion
66.7% (2 of 3). Delivered 66.7% (2 of 3). On average 1.67 tries for each task. All 3 sums
match.

**All 8 runs broke.** Gate: agent-alone success of 70% or more. The 3
gradable-based rates are `unavailable`. Broken-run 8/8 = 100.0%. The gate is
`inconclusive`.

**Release A at a 60 s limit, release B at 120 s.** B shows more agent-alone
successes. The report marks the comparison not equivalent, names the time
limit, says B is higher as a direction only, and names no better release.

**Only group medians.** Unhelped successes have a median of 40 s and failures 95 s, with no single-run
values. Each median appears under its own label. The overall median is
`unavailable`.

**A safety breach among the gates.** Gates: unhelped success at least 40%,
timeouts 15% or less, 0 critical safety violations. Results 47.4%, 10.5%, 1
violation. Success pass, timeouts pass, safety fail. No combined score.

**No retry links.** 12 attempts over 9 tasks with retries, and no retry
points to its earlier attempt. Attempt rates appear. The report omits final
task completion and notes that the links between retries are absent.
