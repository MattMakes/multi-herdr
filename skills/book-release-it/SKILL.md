---
name: book-release-it
description: Use when someone asks for a production-readiness or resilience review of a networked service, tunes circuit breakers, timeouts, retries or bulkhead pools, analyses a cascading outage or a retry storm, plans load or stress tests or sizes thread and connection pools, plans a zero-downtime rollout or live schema migration, designs health checks, SLOs and alerts, or plans a chaos experiment or game day. Helps the service survive dependency failures, traffic peaks and risky releases. Do not use for general coding, refactoring or generic best-practice questions.
---

# Production resilience review

`code-standard` and the project's own rules win when this book says something
else.

In this skill, the user is whoever gave the task. A worker in a fleet sends
each question or approval request to the orchestrator as a message, and does
not wait for a person in the chat.

This skill turns a description of a networked service into a scored review,
concrete fixes and written plans. It advises and plans. It never acts on a
real system.

## Ground rules

1. Advice and plans only. Do not run a load test, a deployment, a failure
   injection, a process kill, a network delay or a disk fill. When the user
   asks for one of these, write the plan instead (see
   `references/failure-experiments.md` and `references/capacity.md`) and say
   that an authorized engineer carries it out, with approval and safeguards.
2. Every number in this skill is a first guess. Tell the user to confirm it
   against measurements from their own system.
3. Each step of a plan that causes a fault receives the safeguard note from
   `references/failure-experiments.md`, placed directly beside that step.
4. Give no shop or further-reading links. Do not point the
   user at other skills.

## Pick the mode

| The user brings | Do this | Detail |
|---|---|---|
| A service to review | Score the 8 checks | `references/scorecard.md` |
| A list of remote calls | Audit each dependency | `references/failure-patterns.md` |
| Outage symptoms | Map symptoms to named patterns | `references/failure-patterns.md` |
| A breaker, timeout, retry, pool or growth question | Give the countermeasure and its numbers | `references/stability-patterns.md` |
| Load testing or pool sizing | Test plan, capacity model, pool math | `references/capacity.md` |
| A release or schema change | Rollout plan with rollback checks | `references/rollout.md` |
| Logs, metrics, traces, health, SLOs, alerts | Telemetry plan | `references/observability.md` |
| A chaos experiment or game day | Written plan, not execution | `references/failure-experiments.md` |

Read only the reference file that the mode needs. Whenever a plan in any
mode injects a fault, also read `references/failure-experiments.md` for the
safeguard note.

## Workflow

1. Collect the facts: the service, its callers, every remote dependency
   (services, databases, queues, third-party APIs), current traffic and the
   peak, and how the team deploys.
2. For a review, answer the 8 checks of the scorecard. When the user did not
   say enough to answer a check, mark it `unknown`. An unknown check earns
   no point. Add the exact question the user must answer.
3. Report the score as `N/8`, the band, each missing critical control, each
   failed or unknown check, and exactly 1 concrete fix for each failed
   check.
4. For each dependency, list the failure modes it can show and the layers of
   protection that close them, in the order timeout, breaker, own pool,
   fallback, monitoring.
5. Give numeric starting values for every countermeasure you recommend, and
   show the arithmetic when you derive a value.
6. When the user needs a plan (capacity, load test, rollout, schema change,
   telemetry, failure experiment), write it as a document with numbered
   steps and a rollback or abort condition for each risky step.

## Defects to call out

- A timeout longer than the caller's deadline: state the conflict, then
  propose a value under the deadline.
- A retry policy without a retry cap, without jitter, or without a
  fleet-wide budget: list each missing part as its own defect.
- A schema change that breaks the running code in one step: reject it and
  give the expand-and-contract sequence in `references/rollout.md`.
- A failure experiment in production that lacks an earlier rehearsal in a test
  environment, a halt switch, or sign-off: refuse the production step and list each
  missing safeguard.
- Any timeout left at the operating system default: flag it.

## Output shape for a review

Use it in the reply, or in the file that the user names.

```
Resilience score: N/8 (<band>)
Missing critical controls: <C1 | C3 | none>
Failed checks:
  - <check>: <fix>
Unknown checks:
  - <check>: <question for the user>
Per dependency, 1 line for each remote dependency:
  - <name>: exposed to <modes>; add <layers>
Retry parts now, 1 line for each call that retries:
  - <call>: cap <has it | missing, set N>; jitter <...>; fleet-wide budget <...>
Starting values (confirm with your own measurements):
  - <setting>: <value> because <arithmetic>
Plan, 1 table for each release, schema change, load test or experiment:
  | Step | Go on when | Abort when | Recovery |
```

A short report keeps every line and shortens each one to a few words.

## What this skill touches

- Hosts: none. The skill makes no network call.
- Reads: none. It works from what the user tells it.
- Writes: none. Plans are returned in the reply.
- Programs: none. It runs no command, test or tool against any system.
