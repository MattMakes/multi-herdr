<!-- horch-workflow: 1 -->

# Workflow: wf-create-app

## Intake

1. Describe the idea in 1 sentence. Which belief, if false, kills it? [gates: 01]
2. Is there observed user behavior behind the idea yet, or is it a hunch? [gates: 01, 02]
3. What kind of project is it: a weekend experiment, a funded build, or a team that is still forming? [gates: 03, 09]
4. Will a native iOS or macOS client ship? [gates: 08]
5. Can the team reach customers or test users now? [gates: 02]
6. For the first months, how many daily active users do you expect, and how many actions does each one take in a day? [gates: 07]
7. Which repository holds the work, and who owns the release rhythm? [gates: all]

**Skip heuristics:**

- Include 08 only when answer 4 is yes.
- Skip 02 only when the core flow is trivial or already tested with real users.
- Never skip 01 while the idea has no behavioral evidence.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Riskiest assumption and MVP scope | product | `product-lead`, `opus` | `book-lean-startup`, `product-requirements` | `docs/PRODUCT.md` | artifact | `test -s docs/PRODUCT.md` | | operator: Confirm target problem, riskiest assumption, and MVP boundary? | always |
| 02 | Core flow hypothesis and prototype | design | `designer`, `opus` | `book-lean-ux`, `book-continuous-discovery` | `docs/DESIGN.md`, `docs/EXPERIMENTS.md` | artifact | `test -s docs/DESIGN.md` | 01 | operator: Run user validation on the prototype and record results? | always |
| 03 | Clean architecture boundaries | general | `staff-engineer`, `opus` | `book-clean-architecture`, `architecture-review` | `docs/ARCHITECTURE.md` | artifact | `test -s docs/ARCHITECTURE.md` | 02 | | always |
| 04 | Domain language and contexts | ddd | `ddd-decompose`, `opus` | `ddd-understand`, `ddd-decompose` | `docs/app/04-domain.md` | artifact | `test -s docs/app/04-domain.md` | 03 | | always |
| 05 | Tested implementation plan and core slice | general | `staff-engineer`, `opus` | `tdd`, `complexity-sweep`, `create-plan` | `docs/TESTING.md` | scope | `{repo_check}` | 04 | | always |
| 06 | Engineering habits and test oracle audit | general | `qa-engineer`, `sonnet` | `book-pragmatic-programmer`, `test-oracle-audit` | `docs/app/06-habits.md` | scope | `{repo_check}` | 05 | | always |
| 07 | Scale and data-layer design | general | `staff-engineer`, `opus` | `system-design`, `book-ddia-systems` | `docs/app/07-scale.md` | artifact | `test -s docs/app/07-scale.md` | 04 | | always |
| 08 | Native Apple HIG pass | apple | `apple-platform-developer`, `opus` | `apple-hig-guide` | `docs/app/08-apple-hig.md` | scope | `{repo_check}` | 02 | | target includes iOS or macOS |
| 09 | Appetite cut and ship scope | product | `product-lead`, `opus` | `book-37signals-way` | `docs/STRATEGY.md` | artifact | `test -s docs/STRATEGY.md` | 06, 07 | | always |
| 10 | Hidden-complexity sweep | general | `staff-engineer`, `opus` | `book-software-design-philosophy`, `codebase-design` | `docs/TECH-DEBT.md` | artifact | `{repo_check}` | 09 | | always |

## Phase briefs

### 01: Riskiest assumption and MVP scope
- Purpose: Rank the risky beliefs by how badly the product fails if each is wrong, choose the cheapest experiment that can disprove the top one, and set the first-release boundary.
- Rule: Count only observed behavior as evidence, and fix the pass threshold before the experiment starts.
- Done when: `docs/PRODUCT.md` holds the vision, the first-release scope and 1 experiment card with its threshold and decision rule.

### 02: Core flow hypothesis and prototype
- Purpose: Turn the core flow into a prototype that looks real and a session script for real users.
- Rule: No worker acts as a user or contacts anyone. The operator runs the sessions and supplies the notes.
- Done when: `docs/DESIGN.md` holds the flow direction and `docs/EXPERIMENTS.md` holds the session script, the note grid and the verdict.

### 03: Clean architecture boundaries
- Purpose: Arrange the layers so every source dependency points at the business rules.
- Rule: The business rules import no web framework, database driver or UI library.
- Done when: `docs/ARCHITECTURE.md` holds the system context, the layer map and a violation table with owner and priority.

### 04: Domain language and contexts
- Purpose: Agree the vocabulary, split the model where a word changes meaning, and name the core domain.
- Rule: Names in code follow the agreed vocabulary.
- Done when: `docs/app/04-domain.md` holds a context map and a vocabulary table with the columns Term, Meaning and Name in code.

### 05: Tested implementation plan and core slice
- Purpose: Plan the build and deliver 1 thin slice through every layer, with unit tests of the core use cases.
- Rule: The core use-case tests run with no database, server or framework present.
- Done when: `docs/TESTING.md` holds the test strategy and the protected modules, and `{repo_check}` passes.

### 06: Engineering habits and test oracle audit
- Purpose: Set the merge checks and the policy for hacks, and audit that each test fails on a fault you can name.
- Rule: Every habit rule is backed by an existing lint or CI check.
- Done when: `docs/app/06-habits.md` holds the merge checks, the hack policy and the audit result, and `{repo_check}` passes.

### 07: Scale and data-layer design
- Purpose: Estimate average load, peak load and storage from the intake numbers, and choose the storage.
- Rule: Add a cache, a queue or a replica only when a number from this phase calls for it.
- Done when: `docs/app/07-scale.md` holds the estimate, the storage choice and each deferred scaling step with its trigger.

### 08: Native Apple HIG pass
- Purpose: Review the key screens of the native client against the Apple platform conventions.
- Rule: Each departure from the conventions has an approved reason.
- Done when: `docs/app/08-apple-hig.md` rates each finding from 0 to 4 with its fix, and `{repo_check}` passes.

### 09: Appetite cut and ship scope
- Purpose: Fix the time budget of the next release and cut the scope to fit it.
- Rule: The time stays fixed. Unfinished work does not roll over by default.
- Done when: `docs/STRATEGY.md` holds the not-doing list and the shaped next feature.

### 10: Hidden-complexity sweep
- Purpose: Find shallow modules, pass-through methods and knowledge that leaks across boundaries, and propose merges that make modules deeper.
- Rule: Record each proposal. This phase changes no code.
- Done when: `docs/TECH-DEBT.md` lists each design smell with owner and priority, and `{repo_check}` passes.
