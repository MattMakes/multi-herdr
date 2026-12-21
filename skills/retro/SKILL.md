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

**Recorded by the ledger.** Read these with the run's slug:

- `horch ledger status --run <slug>`: each task, its attempts and its state.
- `horch ledger events --run <slug>`: the history of the run, oldest first.
- `horch ledger show T-<n> --run <slug>`: 1 task, with its notes and steps.

Look for: a task with more than 1 attempt, a requeue, a handoff, a held or
parked task and its reason, a failed check, a review finding `F<n>` and how
it was answered or waived, a worker that was replaced.

When `horch ledger status --run <slug>` reports no such run, check the slug
against `horch ledger run list` (every run of the project). If no run matches, write no file:
report the slug and the runs you found, and stop. When the run exists but has
no task and no event, write the file with only the header and `Not enough
evidence`, and report that the run has no recorded evidence.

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
check of your ticket fails until step 4 ran. In the steps, `R` is the absolute
path of `ai_docs/reflections/<slug>`. `<base>` and `<head>` are `base_branch`
and `run_branch` of the run in `horch ledger run list --json`.

1. **List the rules and the changed files.** Run `horch rules list --json` and
   `git diff --name-only <base>...<head>`. When a branch is gone, or the diff
   of a merged run is empty, find the commit `M` that landed the run with
   `git log`. Then `<base>` is `M^1`, `<head>` is `M`, and each `evaluate`
   below also gets `--base M^1 --head M`. When the list is `[]` and the run
   changed no code, write `Language rules: none` and go to section 2. When the
   list is not `[]` and the run changed no code, skip step 2 and step 5.
   Check: both commands exit 0.
2. **Analyse the changed code.** Load the skill `humanize-code`. Run the
   `doctor` of each lane that has one first. Then run its step "Analyse" for
   each changed file that still exists, with 1 output file for each file and
   lane in `R`. Run at most 8 files at the same time. Skip its edits. The lanes
   read the working tree, so it must be at `<head>`. If it is not, run
   `horch ledger worktree scratch retro-<slug>`, then
   `git reset --keep <head>` in that worktree. Run the lanes there, then
   run `horch ledger worktree drop retro-<slug> --reason "retro is done"`.
   Give a lane only the files whose language it reads. A lane that exits 3,
   that fails on a file, or that has no file to read is unavailable: name it
   with `--lane-unavailable` (`A`, `S` or `C`). The other lanes run.
   Check: each lane has a candidate file for each file it reads, or it is named
   as unavailable.
3. **Judge.** Run this command. Repeat `--candidates` for each `a`, `sweep2`
   and `c` file, and `--lane-unavailable` for each such lane.

   ```
   horch rules evaluate --run <slug> --candidates <file> --lane-unavailable <lane>
   ```

   For each line with `(needs judgement)`, and for each rule in a language that
   its lane cannot read, read the changed code. For each pair under
   `Read these pairs for a contradiction:`, read both rules
   (`horch rules show <id>`), the project's `AGENTS.md` and the linter config.
   Write `R/judgements.json`, or `{}` when there is nothing to judge:

   ```json
   {"<rule id>": {"result": "found", "verdict": null, "note": "src/a.rs:12 has the bad pattern"}}
   ```

   `result` is `found` or `clean`. `verdict` is `null`, `"archive"` or
   `"remove"`. `note` is 1 line that names a file and a line.
   Check: each rule that needs judgement has an entry.
4. **Apply.** Run the command of step 3 again with
   `--judgements R/judgements.json --apply`.
   Check: `horch rules evaluate --run <slug> --check` exits 0.
5. **Propose.** Write at most 5 lessons to `R/lessons.json`, as the step
   "Teach" of `humanize-code` says. Do not merge. Ids such as `S-001` repeat
   between the files of 1 lane. So copy each candidate that a lesson cites,
   with its `lane`, into `R/taught.json` as `{"candidates": [...]}`. Give each
   copy a new id, such as `S-101`, and cite that id. For a `reword` verdict,
   write the new text under the same lesson id: the rule id without its
   `<language>-` prefix. Then run `lessons.py check --lessons R/lessons.json`
   and:

   ```
   horch rules import-lessons --lessons R/lessons.json --candidates R/taught.json --run <slug> --from retro
   ```

   For a rule of the project store, add `--level project`.
   Check: it prints `proposed <id>` or `skipped <id>: <reason>` for each lesson.
6. **Record.** Run `horch rules pending --run <slug>`. Put its output and 1
   line for each rule into the block `## Language rules` of `retro.md`.
   Check: each rule that step 4 printed has a line.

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
Not found: <evidence files that were absent, or "nothing">.

## Findings

### 1. <one-line title> (<blocker | major | minor>)
Evidence, ledger: <task ids, events, review findings>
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
- Each finding names its evidence. A finding with no ledger evidence says
  "Evidence, ledger: none".
- When no language rule exists and the run changed no code, the block
  `## Language rules` is the 1 line `Language rules: none`.
- 1 proposal per finding. When 2 findings share a proposal, say so in the
  second one.
- No secret and no private data in the file.
- Keep it short: at most 10 findings. Put the rest in 1 line at the end.

## 5. Report

Read the file back once. Then report its path, the count of findings and the
count of each proposal kind. The orchestrator shows the proposals to the
operator, who decides which ones to act on.
