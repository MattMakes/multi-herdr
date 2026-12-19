# Honest reporting of AI agent evaluation runs

Spec `spec-agent-eval-outcome-report` for the skill `agent-evaluation-reporting`.

An instruction-only skill that guides an agent through turning a set of supplied agent evaluation records into a report. The report keeps each run outcome class separate, ties every rate to a named denominator, keeps latency and cost groups apart, states uncertainty, checks that compared runs used the same setup, and gives a per-gate verdict against thresholds that were fixed in advance. It never runs an evaluation tool itself.

## Purpose

Help a person summarize benchmark, regression, pilot or production evaluation results for an AI agent so that no failure is hidden, no capability is overstated, and every headline figure can be traced back to counts.

## Triggers

- The user asks for a summary or report of evaluation results for an AI agent.
- The result set mixes completions the agent achieved alone with completions where a human stepped in.
- Timeouts, broken-harness runs, retries or partial data change which runs belong in a rate.
- The user wants to compare two agents, prompts, harnesses or releases and asks which one is better.

## Outputs

- A written report with one count and one named denominator next to each rate.
- A record of the experiment setup used for each side of a comparison, with a short label or digest.
- A per-attempt outcome table and a per-task rollup table.
- Separate latency and cost figures for each population that is reported.
- A verdict of pass, fail or inconclusive for each readiness gate, or a statement that readiness is not determined.

## Capabilities

- reads: Evaluation result records that the user supplies
- writes: The report file, when the user asks for one

## Replaced or removed

- R-1 (SUP-02#9): replace. Instead of invoking an outside evaluation runner through a package launcher, the skill reads result records the user already has and computes the outcome table and rates with standard library code only.
- R-2 (SUP-02#11): replace. Instead of an outside runner that writes a dated result file, the skill writes its own report to a path the user names, using only standard library file and date handling.
- R-3 (SUP-02#12): replace. Instead of opening an interactive viewer from an outside package, the skill prints a plain text side-by-side table of the 2 compared setups, their counts, rates and differences.
- R-4 (SUP-02#13): replace. No dependency install step. Any helper the skill ships uses only the standard library, so no requirements file or package install is needed in CI or locally.
- R-5 (SUP-02#17): replace. Instead of a build target that chains the outside runner and its viewer, the skill produces the report and the comparison table from supplied records in one standard library step.

## Public contract

- constant `autonomous_success`: Outcome class for an attempt that the grader accepted with no human intervention.
- constant `assisted_success`: Outcome class for an attempt that succeeded only after a human intervened.
- constant `failure`: Outcome class for an attempt that ended in a gradable failure.
- constant `timeout`: Outcome class for an attempt that used up its declared time or step budget.
- constant `invalid`: Outcome class for an attempt that could not be graded because the harness, environment or input broke.
- constant `unavailable`: Value shown in place of a rate whose base is 0 or whose inputs are missing.
- constant `inconclusive`: Gate or comparison verdict used when data is missing, setups differ, or uncertainty is too large.

## Behaviors

- b1. Given Evaluation records for one or more agent configurations., when The skill starts a report., then It first writes down the setup that a fair comparison depends on: which tasks and how they were sampled, the model and who serves it, the version of the prompt or policy, harness and tool versions, grading rubric, time and retry limits, token or spending budget, environment, and the rule for when a human may step in. It gives that setup a stable label or digest.
- b2. Given Two runs whose recorded setups differ in any material item., when The user asks for a comparison., then The report marks the comparison as not equivalent, describes the difference only as a direction, and does not say that the change to the agent caused it.
- b3. Given A list of scheduled attempts., when The skill classifies outcomes., then Each attempt lands in exactly one of 5 classes: solved by the agent alone, solved only after human help, ended in a gradable failure, ran out of its time or step budget, or could not be graded because the harness, environment or input broke. No attempt is dropped, including retries and broken runs.
- b4. Given Per-attempt data., when The skill builds the attempt table., then For each attempt it keeps, where known: its own id, the task it belongs to (or the seed), which try it was, the earlier attempt it repeats, the setup label, outcome class, number of human interventions, duration, cost, grader evidence, and the reason a run could not be graded.
- b5. Given Tasks that may have several attempts because of retries., when The skill builds the per-task rollup., then Each task keeps the outcome of its first attempt and one final outcome reached after the retry policy that was declared beforehand. An attempt counts once in attempt-level figures, and a task counts once in task-level figures.
- b6. Given The retry policy or the link between a retry and its earlier attempt is unknown., when The report would include final task completion., then The report leaves out final task completion and says why.
- b7. Given The attempt table and task rollup., when The skill computes rates., then Attempt-level rates for agent-alone success, human-helped success, and failure plus timeout use the gradable attempts as the base. The broken-run rate uses all attempts as the base. First-try task completion and delivered-task rate use all scheduled tasks as the base. Final task completion uses the tasks that have a gradable final outcome as the base. Each rate is shown with its numerator and base.
- b8. Given Computed rates., when The report labels them., then Every figure says whether it is per attempt or per task. A per-attempt rate is never called workflow completion. The report also gives the retry rate and the mean number of attempts per task.
- b9. Given Computed counts., when Before the report is final., then The skill checks 3 sums: gradable outcome counts equal the number of gradable attempts, all outcome counts equal the total number of attempts, and task rollup counts equal the number of scheduled tasks. A mismatch is reported, not hidden.
- b10. Given A rate whose base is 0., when The skill would compute it., then The rate is shown as unavailable instead of a number, and every gate that depends on it gets the verdict inconclusive.
- b11. Given Duration, token or cost data., when The skill reports latency or cost., then It reports separate figures for agent-alone successes, human-helped runs measured end to end, and time until a failed run stopped. It never calls a success-only median an overall median, and never merges group medians into one median.
- b12. Given A request for an overall percentile across all runs., when Per-run durations are available., then The percentile is computed from the per-run values, and the report says how timed-out runs were treated. If durations are cut off by a time limit, the report states the rule used or uses a survival-style estimate. Without per-run values the overall percentile is shown as unavailable.
- b13. Given Results from a non-deterministic agent., when The report shows a main rate or a difference between 2 sides., then It shows the sample size and a confidence interval or the spread over repeated runs, and for comparisons the absolute difference. If data is missing, setups differ, or the interval is too wide to separate the sides, the verdict is inconclusive and no winner is named.
- b14. Given Readiness thresholds that were set before results were read, for example a minimum agent-alone success rate, a maximum timeout rate, a ceiling on duration or spend, and no critical safety violations., when The skill makes a readiness call., then It returns pass, fail or inconclusive for each gate separately. Critical safety violations are their own gate and are not averaged into a quality score.
- b15. Given No thresholds or risk requirements were supplied., when The user asks whether the agent is ready., then The report says readiness is not determined and lists the gates that are missing. It does not judge readiness from a success rate alone.
- b16. Given Records that hold secrets, private prompts, personal data or sensitive tool output., when The skill writes the report., then It redacts that content and keeps a stable reference to each piece of evidence.

## Errors

- Counts that do not add up to their totals are reported as a reconciliation error with the size of the gap.
- A rate with a base of 0 is reported as unavailable, never as 0 percent or as a division error.
- Missing retry lineage or missing retry policy blocks the final task completion figure.
- A comparison across different setups is reported as not equivalent.

## Invariants

- Every attempt has exactly 1 outcome class.
- Every rate is printed with its numerator and its base.
- Broken-harness runs and timeouts stay visible even when a score over gradable runs is published.
- Help from a human is never counted as agent-alone success.
- Readiness gates are fixed before the results are read.
- The skill only reads and interprets supplied records. It does not check that the grader is correct, does not rebuild missing records, and does not start evaluation runs.
- The skill needs no model provider credential and no third-party package.

## Test scenarios

- t1. Single attempt per task, no retries. Expected: Gradable attempts 190 of 200. Agent-alone success 90/190 = 47.4%. Human-helped success 30/190 = 15.8%. Failure plus timeout 70/190 = 36.8%. Broken-run rate 10/200 = 5.0%. First-try task completion 120/200 = 60.0%. Final task completion 120/190 = 63.2%. Delivered-task rate 120/200 = 60.0%. Readiness not determined because no gates were given.
- t2. Retries with known lineage and a declared retry policy of 1 retry. Expected: 5 attempts, 4 gradable. Agent-alone success 2/4 = 50.0%. Failure plus timeout 2/4 = 50.0%. Broken-run rate 1/5 = 20.0%. First-try task completion 0/3 = 0.0%. Final task completion 2/3 = 66.7%. Delivered-task rate 2/3 = 66.7%. Mean attempts per task 1.67. All 3 sum checks pass.
- t3. Every run broke. Expected: Agent-alone, human-helped and failure plus timeout rates are shown as unavailable. Broken-run rate 8/8 = 100.0%. The success gate is inconclusive.
- t4. Comparison across different setups. Expected: The report marks the comparison as not equivalent, notes the timeout difference, states the higher rate only as a direction, and names no winner.
- t5. Only group medians are available. Expected: The report shows each group median under its own label and shows the overall median as unavailable.
- t6. Predeclared gates with a safety violation. Expected: Success gate pass. Timeout gate pass. Safety gate fail. The report lists each verdict separately and gives no single combined score.
- t7. Retry lineage missing. Expected: Attempt-level rates are reported. Final task completion is left out with a note that retry lineage is missing.

## Open questions

- Which confidence interval method the report should use by default for success rates is not stated. A Wilson interval is a reasonable default.
- The input record format is not fixed. The skill must accept whatever per-attempt records the user supplies, so a minimal field list may need to be agreed.
- How a run that is cut off by a time limit should be treated in an overall percentile is left to the user; the skill only requires that the rule be stated.
