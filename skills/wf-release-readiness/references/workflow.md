<!-- horch-workflow: 1 -->

# Workflow: wf-release-readiness

## Intake

1. Which release is this: the version, the base ref and the candidate ref? [gates: all]
2. Where is the spec, the issue list or the list of promised changes for this release? [gates: 01, 04]
3. What is the test command, and does it pass on the candidate ref? [gates: 01, 05]
4. Which trust boundaries changed: new endpoints, inputs, secrets, permissions or dependencies? [gates: 02]
5. Which data migrations, config changes or feature flags ship in this release? [gates: 03, 04]
6. How does the release roll out, and how is it rolled back? [gates: 03, 05]
7. Where do the changelog, the user docs and the migration guide live? [gates: 04]

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Spec-compliance audit (default verdict: needs work) | general | `qa-engineer`, `opus` | `test-oracle-audit`, `check` | `docs/release/01-spec-audit.md` | artifact | `{repo_check} && test -s docs/release/01-spec-audit.md` | | | always |
| 02 | Security and threat review | general | `staff-engineer`, `opus` | `security-review`, `threat-model` | `docs/release/02-security.md` | artifact | `test -s docs/release/02-security.md` | | | always |
| 03 | Architecture, migrations, and rollback review | general | `staff-engineer`, `opus` | `architecture-review`, `book-release-it`, `incident-runbooks` | `docs/release/03-rollout.md` | artifact | `test -s docs/release/03-rollout.md` | | | always |
| 04 | Docs, changelog, and migration guide | general | `technical-writer`, `sonnet` | `document`, `dev-docs-style` | `docs/release/04-docs-check.md` | scope | `test -s docs/release/04-docs-check.md` | 01, 02, 03 | | always |
| 05 | Pre-flight and release go/no-go verdict | general | `staff-engineer`, `opus` | `pre-flight`, `ship-run` | `docs/release/05-verdict.md` | artifact | `{repo_check}` | 04 | operator: Approve release go/no-go verdict and rollout plan? | always |

## Phase briefs

### 01: Spec-compliance audit (default verdict: needs work)
- Purpose: Check each promised change of the release against the candidate: is it built, is it tested, and does a test fail when it is broken.
- Rule: Start each item at "needs work". Mark it done only with a test that checks it or a command whose output shows it. Change no production file.
- Done when: `docs/release/01-spec-audit.md` lists each promised change with its status (done, partial, missing), its evidence and its severity, and `{repo_check}` passes.

### 02: Security and threat review
- Purpose: Map each trust boundary that the release adds or changes, name the threats to it, and review the code at each boundary.
- Rule: Report a finding only with the file, the input that reaches it and the effect. Verify each finding before it is reported. Change no production file.
- Done when: `docs/release/02-security.md` lists the changed boundaries, the threats, and each finding with its severity and evidence, or states 0 findings with the scope that was reviewed.

### 03: Architecture, migrations, and rollback review
- Purpose: Review the structural changes, the data migrations, the config changes and the feature flags of the release, and write the rollout and rollback plan.
- Rule: Each migration states if it can run backward, how long it runs and what it locks. Each rollback step states what data it cannot restore. Each outbound call that the release adds has a timeout.
- Done when: `docs/release/03-rollout.md` holds the rollout steps, the signals to watch with their thresholds, and the rollback steps with their limits.

### 04: Docs, changelog, and migration guide
- Purpose: Bring the user docs, the changelog and the migration guide in line with the candidate and with the findings of phases 01, 02 and 03.
- Rule: Edit only docs, the changelog and the migration guide. Run each documented command that is safe to run. A doc does not describe a change that phase 01 marked missing.
- Done when: `docs/release/04-docs-check.md` lists each changed doc, each command that was run with its result, and each command that did not run with its reason.

### 05: Pre-flight and release go/no-go verdict
- Purpose: Run the pre-flight checks on the candidate and write 1 verdict from the findings of phases 01 to 04.
- Rule: The verdict is no-go while a `blocker` finding is open. A `major` finding ships only with a named owner and a date. Do not merge, tag or publish.
- Done when: `docs/release/05-verdict.md` holds go or no-go, the open findings by severity, and the rollout plan; `{repo_check}` passes; the operator approves the verdict.
