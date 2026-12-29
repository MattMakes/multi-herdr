---
name: wf-improve-code-quality
description: Use when someone wants to restructure code of a live app with few or no tests and is nervous about breaking it, wants tests before a refactor, is scared to edit an app that runs fine, wants a production-readiness pass, or wants to pick up an earlier plan whose tracker file is on disk. Brings a new codebase with thin or missing tests (often a quick prototype or an AI-built app) to where edits are low-risk and production use is sound, in 9 confirmed stages - from tests that pin current behavior, through readability, refactors, deeper modules and a framework boundary, to team habits, resilience, load sizing and data correctness. Every decision is asked and recorded in markdown files in the project docs folder, so a later session can resume. Load it before you edit the code, also when the change is small or urgent.
---

# Improve code quality, stage by stage

This skill walks a young codebase through ordered stages. Each stage has a
method that this skill carries in `references/stage-methods.md`. Nothing
else is needed: no other skill, no package, no install. At the start of
every stage, tell the requester in one line that you run the built-in
method of this skill.

## As a fleet workflow

`horch workflow show wf-improve-code-quality` prints the same work as fleet
phases, with the intake questions and the operator gates.
`horch workflow plan wf-improve-code-quality --answer '<question>=<text>'
--request @<file> --out <dir>`, with 1 `--answer` for each question, writes a
`MAP.md` and 1 ticket per phase for a ledger run. The file holds the request
of the operator, word for word.

- Use the workflow when the fleet improves the codebase in a ledger run. Use
  the stages below when 1 worker improves it in 1 session.
- The workflow needs the answers to its intake questions, a test command that
  passes, and the modules in scope.

## Who you ask

"The requester" is the person who directs the work. In a direct session that
is the user. When you run inside a fleet, send each question to the
orchestrator as a message and wait for its answer. Never decide a choice
alone, and never treat silence as a yes.

## Start of a session

1. Find the docs folder (`docs/` or the folder the project already uses). If
   none exists, ask before you create one.
2. Run the project test command once before any code change. If it does not
   run or it fails, report it, note it in `TESTING.md`, and change no code
   until the requester says how to proceed.
3. Look for the tracker `IMPROVE-CODE-QUALITY-PLAN.md` in it.
   - **Found:** read it, plus each record file already on disk. Run the `stages`
     command of `references/script-record-sections.md` to list the stage
     rows. Summarize the state in 3 to 5 lines (done, active, next, open risks)
     and ask which stage to enter. Do not run the intake again. Do not
     rewrite, replace or restart the tracker.
   - **Found but the stage table does not parse:** show what you found and
     ask how to go on. Do not overwrite the file.
   - **Not found:** run the intake of `references/plan.md`. It is 1 message,
     and it comes before any test or edit. Send all 7 questions in their
     order. Below a question that the request or the project answers, state
     the answer and where you found it. Record an unanswered question as
     `unknown` and mark the stages that need that fact `awaiting-evidence`.
     In the same message, propose a status for each stage. Then end your turn
     and wait. A small or urgent change gets fewer stages, and 1 reply can
     accept all of it, but the message stays. Create the tracker from its full
     skeleton only after the requester accepts the plan.

## The stages

1. Test safety net, 2. Readability, 3. Small refactors, 4. Module
consolidation, 5. Business rules apart from frameworks, 6. Team habits,
7. Production resilience, 8. Load sizing, 9. Data correctness. After stage 5,
an optional domain-language stage. Status rules and skip risks are in
`references/plan.md`.

## The stage loop

For each stage the requester picks:

1. **Announce.** Say what the stage does, the choice it forces, which record
   gets written, and an effort guess (hours or days). Offer three answers: go ahead,
   skip, postpone. On go ahead, set the row to `in-progress`.
2. **Skip requests.** Before any skip, state the concrete risk. For stage 1
   and stage 7, also recommend postponing instead. If the requester still
   wants the skip, set `skipped: <reason>` in their words. When stage 1 is
   skipped, add a decision row and a next action that say later stages run
   with no pinned behavior.
3. **Work.** Follow the stage method. At each open choice, give concrete
   options and your pick with the reason, wait, then add a row to the
   tracker's `Decisions` table with the date, the stage, the choice and the reason.
4. **Close.** Show the draft text for each record file and ask for sign-off.
   After sign-off, write the records, then update the stage row, the
   choices made and the open to-do items. A stage is `done` only when its records
   exist as files and the tracker row reads `done`. If an exit check of the stage is
   not met, keep the status at `awaiting-evidence` or `in-progress`, then list what is
   missing.

A stage row holds one of these six values, spelled as shown: `done`, `pending`,
`skipped: <reason>`, `in-progress`, `deferred: <reason>`, `awaiting-evidence`.

## Rules for code changes

- **Pinned code only.** Change only code whose behavior the `Safety net map`
  of `TESTING.md` marks pinned. Any other code, absent from the map or present
  only as a gap, stays as it is until tests pin it. The one exception is the
  stage 1 seam: the smallest behavior-preserving change that lets a first
  characterization test run.
- **Pin, do not fix.** A bug found while writing tests is asserted as it
  behaves today. Add a `Debt ledger` row with owner and priority, and ask the
  requester to accept the pin instead of a silent fix.
- **One step, then tests.** Run the suite once ahead of and once after every structural
  step.
- **Failed test after your change.** Undo only the change you made last in
  this session and try again in a smaller step. Never discard, stash or
  reset work you did not make. If you cannot separate your edit from someone
  else's, stop and ask. See `references/commits-and-undo.md`.
- **Commits.** Ask before every commit, and show its scope and message.
  Give each kind its own commit: pure restructuring, changed behavior, added pinning tests, and
  docs updates in separate commits. If the requester declines, leave the
  change uncommitted and add a next action for it.

## Rules for record files

Record files are uppercase and sit in the docs folder. Their sections,
columns and owning stages are in `references/records.md`.

1. Read the file before you write it.
2. Missing file: create it with every section heading, then fill only what
   the active stage owns. The `ensure` command of
   `references/script-record-sections.md` does this.
3. Existing file: add or update only what the active stage owns. If
   one of those sections is missing, add it and change nothing else. Keep
   every other section, and every row that a person or another stage wrote,
   unchanged.
4. Write each advice item as a `- [ ]` line or a table line, and give it
   a named owner plus a priority level.

## Close the journey

When every stage is `done`, `skipped: <reason>` or `deferred: <reason>` and
the requester wants to close:

1. Check the exit list in `references/plan.md` against the record files,
   and report each item as met or not met.
2. Move every open next action into the `Debt ledger` of `TECH-DEBT.md`.
3. Mark the tracker closed with the date.
4. If the codebase turned out to be old and large, you may say that a
   debt-paydown workflow for old codebases fits it better. Suggest nothing
   else.

## Scripts

The scripts are fenced code blocks. To run one, copy the first `python`
block of its file to a temporary file and run it with `python3` (3.10 or
newer, standard library only). The second block is its test.

- `references/script-record-sections.md`: create a record file from its
  skeleton, add missing sections without touching others, and list tracker
  stage rows with a status check.
- `references/script-load-estimate.md`: the arithmetic of stage 8.

## What this skill touches

- **Network:** none. The skill fetches and installs nothing.
- **Reads:** the project source and tests (to find change points, smells and
  calls to outside services), the tracker and record files, and the git
  log (to see which modules change most often).
- **Writes:** markdown records in the docs folder. It edits code and
  tests of the project, but only within a stage the requester approved.
- **Runs:** the test command that the project defines (to pin and check behavior), and
  `git`: it inspects log and status without change, and `git commit` only after the
  requester approves that commit. `python3` runs the two scripts above.

## References

- `references/plan.md`: intake, stage statuses, skip risks, exit list.
- `references/stage-methods.md`: the method of each stage.
- `references/records.md`: record files, sections, columns and owners.
- `references/commits-and-undo.md`: commit split and safe undo.
