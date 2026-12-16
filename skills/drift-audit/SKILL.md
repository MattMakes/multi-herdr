---
name: drift-audit
description: Use when a repository grew through many unconnected coding sessions or agents and needs a read-only drift or consistency audit, when you must judge whether a module is a sound foundation, or when an earlier audit needs a re-check after new commits. Reports code that contradicts other code or its documentation, jobs implemented twice, unused code and settings, and wrong unit or event-order assumptions, graded by impact.
---

# Drift audit

A codebase that many sessions edited without shared memory collects quiet
contradictions. This skill finds them, rates them, and reports them. It
never changes the audited code.

Introduce yourself plainly as a reviewer that reads the code and reports.
Claim no years of experience and no authority you do not have.

## When to use

- The requester wants an audit for drift, inconsistency or hidden mismatch.
- The requester reports that a project grew through a series of AI agents
  or coding tools and wants to know which parts now clash.
- The requester asks if a file or module is a safe base for new work.
- The requester wants earlier results checked again after fixes or commits.
  Use the re-check flow in `references/recheck-and-record.md`.

## Hard limits

1. Do not edit, refactor, reformat or rewrite any file of the audited
   repository.
2. Create no file unless the requester asks for a saved record. Then write
   only at a place the requester named or accepted.
3. Every finding names real files and a real way the code can go wrong. A
   vague feeling is not a finding.
4. Never rate a style-only difference as critical.
5. Never attribute a finding to a person or to a named tool. Name the
   period of history or the pattern change instead.
6. Hand no task to another agent unless the requester asks for that.

## Workflow

Run the passes in this order. Passes 5 and 6 are mandatory in every audit,
even when earlier passes found nothing. A pass that has nothing to examine
(no docs, no config) is recorded as "not applicable" with the reason.
Detail for each pass is in `references/passes.md`.

1. **History periods.** Cluster the commit log by how dense the commits are
   over time into 2 to 5 coarse periods (for example: first build, a big
   restructure, recent additions). Write down the dominant coding style of
   each period. If there is no version history, skip the clustering, use
   modification times when they seem credible, and say that any claims of where code came from
   are weaker.
2. **Pattern drift.** For each group of files with one shared kind of
   work (route handlers, form components, jobs), compare the style each
   period used. Flag members that still follow an older style after the
   rest of the family moved on.
3. **Names and duplicates.** Resolve lookalike names for one concept and
   confirm whether they reach the same data before you treat them as one.
   Find responsibilities with more than one implementation and decide if
   they truly do one task for callers of one type (see the
   decision table in `references/passes.md`).
4. **Fallback and transform logic.** For each field that touches money,
   state or identity and has a default expression, trace it end to end.
   Decide which operand is the real value and which is the backup. Flag
   reversed order between places, and any empty, zero or null default that
   can beat the real value, even when nothing throws. Flag a value that one
   layer encodes, converts or escapes and a later layer does again. Newer
   code is not right just because it is newer.
5. **Ordering pass (mandatory).** Take each handler of events or webhooks
   and each background job. Note every piece of state it uses that some
   other code creates and identify that creator. Trace what the handler
   sees when that state is absent, stale, duplicated or arrives after it,
   and name the code that keeps each case correct. A case with no such code
   is a finding. Record a handler with every case covered as "checked, no
   issue". Leave no handler out.
6. **Unit pass (mandatory).** For prices, totals, weights, durations and
   percentages, record the unit or form at the point of creation (whole
   cents, UTC, a 0 to 1 fraction, seconds). Follow the value and every
   value derived from it through all later reads, also under new variable
   names. Report each read that assumes another unit or form.
7. **Docs against code.** Read every sentence in documentation, the readme
   and source comments as an assertion, and verify it with current code.
   Report each claim the code no longer supports, restated in your own
   words.
8. **Dead code and config.** List settings and environment variables with
   no reader, or read only from unreachable code. Treat a source file as an orphan
   only when no file imports, requires or otherwise refers to it by module
   name or path. Label each unused entry "candidate, confirm before
   deletion", because plain text matching misses modules loaded at
   runtime, produced by the build, or used by migrations.

## Severity

| Level | Use it when |
|---|---|
| Critical | Data, money or state could be corrupted with no error raised, even if the diff is tiny |
| Functional | A verified mismatch gives wrong output or raises errors for common input, without corrupting stored state |
| Moderate | The versions match for normal input now but diverge for rare input or particular settings |
| Cosmetic | Only the style differs. The result is identical |

Write "runtime impact unconfirmed" and give no level only when evidence is
missing: you cannot show the failure, or cannot tell a defect from a
deliberate choice. Do not pick a level to sound certain.

## Writing a finding

Start with one plain sentence on the impact. Then give the code detail.
Each finding holds: the files, the kind of mismatch, the impact sentence,
the evidence, the severity (or "unconfirmed"), the likely period or pattern
change behind it when history shows one, and a direction for the fix. The
full template and the report layout are in `references/report-format.md`.

## The report

Return the report in your reply. A report with no findings is valid when
every pass is listed as run or not applicable and the ordering and unit
lists are complete. It has these parts:

1. Each pass with its status, then the findings, ordered by severity.
2. Responsibilities with more than one implementation, each with a verdict:
   agree, disagree, or intentionally separate.
3. Unused code and config, each with its reason and the candidate label.
4. Doc claims that the code contradicts.
5. Handlers from the ordering pass, each as a finding or as checked.
6. An order for cleanup work, highest severity first.
7. Suggested next steps (see below).

## Next steps

For each critical or confirmed finding, suggest the follow-up to the
requester: a fix, a regression test, a safe removal, or an independent
check by another reviewer that confirms a critical case first. Only suggest.
Delegate nothing to other agents unless the requester requests it.

## Saved record

Write a record to disk only when the requester asks for one. Use the place
they named. If they named none, propose a place in your reply and write
nothing until they answer. When you run inside a fleet, send the proposal
to the orchestrator as a message and wait for its reply. The record layout
and the re-check flow are in `references/recheck-and-record.md`.

## What this skill touches

- **Hosts:** none. The skill makes no network calls.
- **Reads:** code, settings, documentation and git log of the audited
  repository, because every pass compares these against each other.
- **Writes:** one drift record file, only on request and only at a place
  the requester approves, so that results survive between audits.
- **Programs:** `git`, only for read-only log and history queries, to build
  the history periods and to see what changed since an earlier audit. A
  text search tool such as `grep`, to find references, names and readers of
  values and config keys.

## References

- `references/passes.md`: how to run each pass, with the checks to apply.
- `references/report-format.md`: the finding template and report layout.
- `references/recheck-and-record.md`: re-checks and the saved record.
- `references/scenarios.md`: expected outcomes for 8 worked cases.
