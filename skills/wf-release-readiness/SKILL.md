---
name: wf-release-readiness
description: "Use when a release candidate needs a go/no-go verdict before it ships: audit it against its spec, review security, architecture, migrations and rollback, check the docs and changelog, then run pre-flight. A 5-phase workflow that starts at needs work and ends at a no-go or an operator-approved go."
---

# Workflow: release readiness

This workflow decides whether a release candidate is ready to ship. Each
review starts from the verdict "needs work". The candidate moves to "go" only
with evidence: a passing check, a cited file, a command and its output. The
last phase writes 1 go/no-go verdict, and the operator approves a go.

`horch workflow show wf-release-readiness` prints the guide, the intake
questions and the phases.

## When to use

- A version is cut, or about to be cut, and someone must say if it can ship.
- A release holds a data migration, a config change, a new dependency or a
  changed trust boundary.
- The release needs a written rollout and rollback plan.
- The team wants 1 record of what was checked before a release.

Do not use it to build the release. It reviews a candidate.

## Phases

| Id | Phase | Output |
|---|---|---|
| 01 | Spec-compliance audit (default verdict: needs work) | `docs/release/01-spec-audit.md` |
| 02 | Security and threat review | `docs/release/02-security.md` |
| 03 | Architecture, migrations, and rollback review | `docs/release/03-rollout.md` |
| 04 | Docs, changelog, and migration guide | `docs/release/04-docs-check.md` and doc edits |
| 05 | Pre-flight and release go/no-go verdict | `docs/release/05-verdict.md` |

Phases 01, 02 and 03 run in parallel. Phase 04 waits for all 3. Phase 05
waits for phase 04. The operator approves a go verdict and the rollout plan
inside phase 05, as step 3 below says.

## How the orchestrator runs it

1. Answer each question under `## Questions` of
   `horch workflow show wf-release-readiness` from the repository. Send a
   question that the repository cannot answer to the operator. The plan needs
   an answer to every question without a default.
2. Plan the phases. Run `horch workflow plan wf-release-readiness --answer
   '<question>=<text>' --check '<cmd>' --dry-run`, with 1 `--answer` for each
   question, where `<cmd>` is the test command from intake. Then replace
   `--dry-run` with `--request @<file> --out <dir>`, where `<file>` holds the
   request of the operator, word for word. It writes `MAP.md` and 1 ticket
   per phase. Each ticket holds the persona, the skills, the check and the
   brief of its phase.
3. Before phase 05 finishes a go verdict, ask the operator to approve it and
   the rollout plan. Send the verdict file and the candidate SHA.
   Record the answer in the verdict file as `Operator answer: approve <SHA>`
   or `Operator answer: reject <SHA>`. A rejected go becomes no-go. A no-go
   needs no approval. Without an approval for that SHA, the release does not
   ship.

## In 1 session

When 1 agent does the whole review, it keeps every phase, also for a quick
answer. Then the reports are short.

1. Run steps 1 and 2 above first, the plan only with `--dry-run`.
2. Write the reports 01, 02 and 03 before you edit a doc.
3. Edit the docs, write the report 04, and commit.
4. Only then run the test command and each pre-flight check, on that commit.
   A run before the doc edits does not count for the verdict.
5. Write the report 05 from that output.

## Rules for every phase

- The default verdict of each review is "needs work". The reports 01, 02 and
  03 open with the line `Start verdict: needs work`. A reviewer changes it
  only with evidence that a reader can check again.
- Each finding has a severity: `blocker` stops the release, `major` needs a
  fix, or a named owner and a date, before the release, `minor` can ship.
- A failed or unfinished mandatory check is a `blocker`. It is recorded in
  the artifact, and it does not stop a review phase from landing. Phase 04
  cannot land while the repository check is red.
- A review phase writes its findings and changes no production file. A fix
  becomes a new ticket that the orchestrator adds.
- Phase 04 edits only docs, the changelog and the migration guide.
- A claim about the release names its source: the spec line, the file, the
  commit or the command output.
- A worker that needs a decision sends a question to the orchestrator and
  continues its independent work. No phase waits for a person in chat.

## Outputs

- `docs/release/01-spec-audit.md`: each promised change, its status
  (done, partial, missing) and the evidence.
- `docs/release/02-security.md`: the changed trust boundaries, the threats,
  the findings and their severity.
- `docs/release/03-rollout.md`: the migrations, the rollout steps, the
  signals to watch, and the rollback steps with their limits.
- `docs/release/04-docs-check.md`: each doc, changelog and migration-guide
  change, and each documented command that was run.
- `docs/release/05-verdict.md`: go or no-go, the candidate SHA, each check
  result, the open blockers, the rollout plan, and, for a go, the operator
  answer for that SHA.
