---
name: wf-remove-technical-debt
description: Use when a team is afraid to change an old, fragile production codebase, wants less technical debt while it keeps shipping, or someone proposes to rebuild the system from scratch. Pays the debt down in 8 ordered stages with no rewrite. Tests come first, each decision is asked and recorded, and the state lives in markdown files so a later session can resume.
---

# Remove technical debt

This skill moves a working codebase toward code a team can change safely, 1
stage at a time, while the product keeps shipping. Stage 1 pins with tests
whatever code the next edits touch. Every later stage relies on those tests.

## As a fleet workflow

`horch workflow show wf-remove-technical-debt` prints the same work as fleet
phases, with the intake questions and the operator gates.
`horch workflow plan wf-remove-technical-debt --answer '<question>=<text>'
--request @<file> --out <dir>`, with 1 `--answer` for each question, writes a
`MAP.md` and 1 ticket per phase for a ledger run. The file holds the request
of the operator, word for word.

- Use the workflow when the fleet pays the debt down in a ledger run. Use the
  stages below when 1 worker pays it down in 1 session.
- The workflow needs the answers to its intake questions, a test command that
  passes, and the modules in scope.

## Ground rules

1. Never recommend a rewrite of the whole system. When someone proposes one,
   explain the staged path of this skill instead.
2. The user makes every decision. Ask, record the answer, then act.
3. A write to a record file touches only what the active stage owns.
   Text by a person or another tool stays exactly as it was.
4. When a capture test exposes a defect, log it in the debt queue. Do not
   fix it quietly.
5. Never revert or discard work that you did not make.
6. Make no commit without the user's approval.
7. Before any skip, name its risk, and skip only on an explicit yes.
8. This skill carries its own method for every stage in
   `references/stages.md`. It needs no other skill and installs nothing. Tell
   the user this when a stage starts, and do not suggest an install command.

## Who decides

"The user" is the person who runs the session. When this skill runs as a fleet
worker with no person in the pane, send each question to the orchestrator as a
message, end the turn, and treat the reply as the user's answer.

Every question gives concrete options, names the option you recommend, and
says why. Write each answer to `Decisions` in the plan: date, stage, choice,
reason.

## Record files

Every record goes in the docs folder of the project (the existing `docs/`
folder, or the folder the user names). File names are upper case.

| File | Sections |
|---|---|
| `DEBT-PAYDOWN-PLAN.md` | Context, Stage Status (stage, status, method, output file, date), Decisions (date, stage, choice, reason), Next Actions |
| `TESTING.md` | Test Strategy (with pinch points), Safety Net (module, behavior covered, test file, coverage gap), Coverage Backlog, CI Gates |
| `TECH-DEBT.md` | Debt Queue (item, location, risk, type, effort, priority, owner, status), Smell Table (one row per smell with where it is, the refactoring and its state), Code Added Beside Old Code, Debt Budget Policy, Conventions |
| `ARCHITECTURE.md` | Layer Violations (violation, location, fix, status), Decision Log, Context Map, Domain Vocabulary |
| `RELIABILITY.md` | Outbound Call Audit (dependency, breaker, timeout, own pool, retry and backoff, status), Queries and Resource Use, Health Checks and Metrics, Deploy and Release |

`TECH-DEBT.md`, `TESTING.md`, `ARCHITECTURE.md` and `RELIABILITY.md` use the
same names as the sibling skill `wf-improve-code-quality`, so both skills can
share them.

A stage row holds one of six values: `done`, `pending`, `skipped: <reason>`,
`in-progress`, `deferred: <reason>`, `awaiting-evidence`.

Write each piece of advice as a `- [ ]` line or a table line that names
who owns it and how urgent it is.

The helper `references/script-debt-docs.md` (Python standard library) ranks
files by change count, reads the stage table, and creates or completes a
record file without touching existing bytes.

### Writing a record file

- File absent: create it with all of its section headings (`ensure`), then
  fill only what the active stage owns.
- File present: read it first. Add or update only what the active stage
  owns. Keep every other section, also headings you do not know, byte for
  byte.

## Start

Look for `DEBT-PAYDOWN-PLAN.md` in the documentation folder.

### The plan exists

1. Run `plan-status` on it and read every record file.
2. Sum up the state for the user in 3 to 5 lines: stages done, the active
   stage, open decisions, the next action.
3. Ask which stage to continue. Do not run the intake again.

When `plan-status` finds no stage table or a bad status, show the user what
the file holds and ask how to continue. Do not overwrite the plan.

### No plan yet: intake

The intake is 1 message, and it comes before any test, edit or commit, because
the stages build on the answers. A request to do the work, or to commit it, is
no answer. Look for an answer to each question in the request and in the
project. Then send all 7 questions in this order, and below them a proposed
stage plan with the option that you recommend and why. Below a question that
has an answer, state the answer and where you found it, so that the user can
correct it. End your turn and wait for the reply. When the user is short on
time, 1 reply can accept the answers and the plan. The message stays.

1. What is the system for, what is its size and age, and what damage can
   an outage or bug cause?
2. Which file changes next? Which files change most in history, and which
   files does the business rely on most? (Run `churn` on the git log.)
3. Is there a test suite? Does it pass in CI, or is it switched off?
4. Which framework and data access layer does it use, and which database? Is domain code kept
   in controllers or in data models?
5. Do real users depend on it? Which outside services does it call (payment,
   mail, queues)?
6. Does anyone propose to rebuild it from scratch?
7. How many stages do you want to run now?

Ordering advice: stage 1 is always first. Stages 1 to 3 bring the quickest
return. Stages 5 to 8 pay off when module boundaries are what slows the team.
Bring stage 7 forward when real users depend on outside services.

The proposed plan has a status for each stage. Stages the user does not want now
get `deferred: <reason>`. Write the plan (`ensure ... plan`) only after the
user accepts it.

## The stages

| # | Stage | Main file |
|---|---|---|
| 1 | Test safety net: it gates every later stage | `TESTING.md` plus `TECH-DEBT.md` |
| 2 | Named restructuring, one recipe per smell | `TECH-DEBT.md` |
| 3 | Readability | `TECH-DEBT.md` |
| 4 | Complexity | `TECH-DEBT.md` |
| 5 | Dependency direction | `ARCHITECTURE.md` |
| 6 | Durable team habits | `TECH-DEBT.md` |
| 7 | Production resilience | `RELIABILITY.md` |
| 8 | Domain decomposition | `ARCHITECTURE.md` |

The method, user choices and end condition of each stage are in
`references/stages.md`.

### Enter a stage

1. Explain the purpose of the stage, the choice it forces, which file
   gets written, and the effort estimate (`Effort` line).
2. Offer 3 options: go ahead, skip, postpone.
3. On go ahead, set the row to `in-progress`.
4. Run the project test command. When the suite fails before the stage
   starts, tell the user. The stage cannot become `done` while the suite fails.

### Skip a stage

State the risk before you accept a skip, and ask for confirmation:

- Stage 1: without it, no later change can be checked.
- Stage 7: without it, 1 slow outside service can take the live system down.
- Other stages: name what stays unchecked.

On confirmation, set `skipped: <user's reason>` and add a `Decisions` row.

### Coverage rule

Stage 1 builds the safety net, so this rule does not block it. Before a later
stage changes production code, look it up in the `Safety Net` table. When the
code has no entry under `Behavior covered`, or only appears under `Coverage gap`,
tell the user, and offer capture tests first (stage 1 method). If the user
does not want those tests now, leave the code unchanged.

### Close a stage

1. Show the user a draft of each record file change.
2. After approval, write the files.
3. Update the stage row, `Decisions` and `Next Actions` in the plan.
4. A stage counts as finished once its records exist as files and the plan row reads `done`.

### Extra stages

When the work shows scale limits, unsettled questions about where data lives, or
a team split that clashes with how the code is divided, offer an extra stage. Put a stage for
scale or storage after stage 5, and a stage about teams next to stage 8. Add its row
to the plan, then run it under the rules every other stage follows.

## Commits and undo

- Each commit has 1 purpose: structure only (tests pass), behavior change,
  new safety tests, or record file updates. Do not mix them.
- Show the proposed commit (files and message) and wait for approval.
- When the user declines, leave the changes uncommitted and add the pending
  work to `Next Actions`.
- When a test fails during a refactoring step, undo only your own last step:
  edit your own lines back by hand. Do not use a git command to restore a
  file, because git runs here only for history and approved commits. Do not debug
  forward. Keep every change that someone else made in the working tree, then
  tell the user what you undid.

## Exit review

When the user asks to wrap up, check these 5 items against the files:

1. Each changed module has passing capture tests.
2. Each outside call has a timeout, and each service the product cannot lose
   is behind a breaker and an isolated pool.
3. Reworked modules hold no framework imports and no ORM imports.
4. A context map exists, and at least 1 clean context is behind a translation
   layer.
5. Each hack is tracked, and a debt budget policy exists.

Report each item as met or not met. Give every stage a final status of `done` or
`skipped: <reason>`. Turn each unfinished to-do item into a debt queue row.

When the codebase started as a young prototype, you can mention
`wf-improve-code-quality`, a related skill that takes a prototype to production
readiness. Name no other follow-up skill.

## What this skill touches

- Network: none.
- Reads: the code and tests of the project, the documentation folder, and git
  history (to rank files by change count).
- Writes: the markdown records in the docs folder. It edits code and tests
  only within the scope the user approved.
- Runs: the test command that the project defines, `python3` for the helper script, and
  `git` for history queries and approved commits.
