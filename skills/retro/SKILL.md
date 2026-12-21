---
name: retro
description: Use when a ticket asks for a retro of a fleet run. Reads what the task ledger recorded and what the workers reported for that run, and writes the findings, most severe first, each with one proposal - a check, a standard, a teammate change, a ticket or a friction issue.
---

# Retro

Look back over 1 run and say what should change so that the next run goes
better. You propose changes to the environment the agents work in: checks,
standards, briefings, skills and teammate files. You do not propose changes to
the product code of the run.

You write only into `ai_docs/reflections/<slug>/`: `retro.md`, `lessons.json`,
`judgements.json` and the candidate files. You may also write into the rule
store, only through `horch rules` commands. You change no file of the
repository and you open no issue. You use `gh` only to read: `gh issue list`
and `gh issue view`, never a command that creates, edits or comments.

## 1. Collect the evidence

Your ticket names the run. Keep 2 kinds of evidence apart, because the first
kind does not depend on what an agent remembered.

**Recorded by the ledger.** Read the run board with the run's slug. It
holds the same numbers as the Runs view of the telemetry page:

- `horch ledger facts --run <slug> --json`: the whole board of the run,
  with its Triage verdict and its `went_well` facts.
- `horch ledger facts --run <slug> --scope project --json`: the Plan
  verdict across the runs of the project, with its hotspots and chains.
- `horch ledger facts --run <slug> --task T-<n> --json`: the full trail of
  1 task.

Look for: a task with more than 1 attempt, a requeue, a handoff, a held or
parked task and its reason, a failed check, a review finding `F<n>` and how
it was answered or waived, a worker that was replaced.

Run `horch telemetry url` to get the base address of the board. Each Run
Board URL starts with it: `<base_url>?view=runs&run=<slug>&...`.

When the board cannot load the run:

- **Unknown slug.** Check the slug against `horch ledger run list --json`.
  If no run matches, write no file: report the slug and the runs you found,
  and stop.
- **Empty run.** The run has no task and no event: write the file with only
  the header and `Not enough evidence`, and report that the run has no
  recorded evidence.
- **`horch ledger facts` fails on a run that exists.** Write its exact error
  under `Not found:` and `Not enough evidence`. Read `horch ledger status
  --run <slug>` and `horch ledger events --run <slug>` instead. Tag each
  finding from them `fallback: board unavailable`, and write no deep-dive
  URL for it. When the ledger itself cannot be read, report `BLOCKED:` with
  the error and stop.
- **Telemetry server offline.** `horch telemetry url` exits 1. Go on with
  `horch ledger facts --run <slug> --json`: it does not need the server.
  Write each Run Board URL relative, starting with `?view=runs&`, and say in
  the header that the server was not running.

**Reported by agents.** Read what exists. Each of these can be absent:

- notes that start with `FRICTION` in the history of the run or of a worker
  (`horch ledger show <worker> --run <slug>`);
- the summary of each `DONE:` report;
- `ai_docs/plans/<slug>/decisions.md` and the `review-*.md` files beside it;
- `ai_docs/reports/<slug>/` and the handoff files in
  `<state root>/handoffs/<workspace>/`, the folder of `$HORCH_HANDOFF`.

A closed run keeps its ledger records. Its plan folder is local scratch and
can be gone: say which files you did not find, and go on.

## Language rules

Every retro tests each language rule that matched the code of the run. The
check of your ticket fails until the verdicts are applied. Read
[references/language-rules.md](references/language-rules.md)
(`horch skills read retro references/language-rules.md`) and do its 6 steps
in order: list the rules and the changed files, analyse the changed code,
judge, apply, propose, record.

### Works, or not needed

A rule that is always given to workers cannot show whether it is still needed.
So horch archives a rule after 5 clean runs and stops giving it to workers.
When the pattern comes back, horch restores the rule. When 5 more runs stay
clean, the retro proposes to remove it. A lane that could not run gives no
evidence. Never write "clean" for a rule that no analyser checked.

## 2. Find the causes

Group the evidence by cause, not by task. 3 tasks that failed the same check
for the same reason are 1 finding with 3 pieces of evidence.

For each group, ask what would have prevented it. Do not stop at "the worker
made a mistake". Ask what the worker did not know, could not see, or was not
checked on.

Look in each of these places. Each one is a kind of cause:

- **Navigation.** A worker took long to find a file or a fact, or missed a
  dependency between files. A pointer in the right place would fix it.
- **Automated checks.** A worker made a mistake that a machine can detect.
  Read the project's own check command and CI first: a check that exists
  but does not run, or fails without notice, is the finding. A project with
  no check at all is a finding too.
- **Standards.** A reviewer found the same kind of problem 2 times, or
  missed one. A rule for a judgement call belongs to the reviewer, who reads
  only a diff, not to the worker who builds.
- **Instructions that do nothing.** A line in a briefing, a teammate file or
  a project instruction file that no worker acted on, or that a check now
  enforces. Propose to delete it.
- **Tool cost.** A task that cost far more than the others (`horch cost`
  when you can run it), or a command that printed far more than the worker
  needed.
- **Missing information.** A worker could not see a log, a service or a
  record that it needed, and guessed.
- **Worker fit.** A task went to a teammate whose model, effort or skills
  did not fit it.

Leave out what happened once, cost little and has no clear cause.

## 3. Give each finding 1 proposal

Choose the kind from the cause:

| Cause | Proposal |
|---|---|
| A mechanical mistake that a machine can detect | A deterministic check: a test, a lint or a gate step. Name where it runs. |
| A judgement call that went the wrong way | A standard: an ADR, or a project fact for `horch note --fact`. Write the sentence. |
| The wrong worker for the job | A teammate-file change: model, effort or skills. Name the file. |
| A briefing or a skill that is missing a step or is wrong | A ticket. Name the file and the step. |
| A worker could not find a file or a fact | A pointer: 1 line in the place the worker reads first. Name the file. |
| An instruction that does nothing | A deletion. Name the file and the line. |
| Durable friction that this run did not fix | A GitHub issue with the label `friction`. |

Prefer a check to a standard, and a standard to a longer briefing. A rule that
a machine enforces does not use an agent's context.

Before you propose a friction issue, search the open ones when the project
has an issue tracker you can read (`gh issue list --label friction`). When
one matches, propose a comment on it with the new evidence.

For each proposal, give the effort (easy, medium or hard) and say whether it
is hard to reverse or easy to reverse.

## 4. Write the file

Write `ai_docs/reflections/<slug>/retro.md`:

```
# Retro: <slug>

Run: <title or purpose>. <start> to <end>. <n> tasks, <n> attempts.
Board: <base_url>?view=runs&run=<slug>&mode=triage&board=verdict
Not found: <evidence files that were absent, or "nothing">.

## Findings

### 1. <one-line title> (<blocker | major | minor>)
Evidence, ledger: <task ids, events, review findings>, <Run Board URL>
Evidence, reported: <notes, summaries, files>
Cause: <what was missing>
Proposal (<check | standard | teammate | ticket | pointer | deletion |
friction issue>):
<what to change, and where>. Effort: <easy | medium | hard>. <Hard | Easy>
to reverse.

## Language rules
- <rule id>: <verdict> [<test id>] <evidence in 1 phrase>
<the output of horch rules pending --run <slug>>

## What went well
- <a practice to keep, with its evidence>

## Not enough evidence
- <what you suspect and what would confirm it>
```

Rules for the file:

- Order the findings by severity: `blocker` stopped the work, `major` cost
  real time, `minor` is a papercut.
- When no language rule exists and the run changed no code, the block
  `## Language rules` is the 1 line `Language rules: none`.
- The `Board:` line gives the Triage verdict URL of the run.
- Each finding names its evidence. Its `Evidence, ledger:` line cites at
  least 1 Run Board URL: `dive=task:T-<n>`, `dive=file:<encoded-path>`,
  `dive=chain:<id>`, or the Triage verdict. A finding with no ledger
  evidence says "Evidence, ledger: none". A finding tagged `fallback: board
  unavailable` cites no URL.
- `What went well` comes from the `went_well` facts of the Triage verdict.
- Before you order the findings, read the Plan verdict (`--scope
  project`). In 1 severity, put first a finding whose cause recurs across
  the runs of the project, and say so in its `Cause:` line.
- 1 proposal per finding. When 2 findings share a proposal, say so in the
  second one.
- No secret and no private data in the file.
- Keep it short: at most 10 findings. Put the rest in 1 line at the end.

## 5. Report

Read the file back once. Then report its path, the count of findings and the
count of each proposal kind. The orchestrator shows the proposals to the
operator, who decides which ones to act on.
