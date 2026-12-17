<!-- horch-workflow: 1 -->

# Workflow: wf-create-app

## Intake

1. Describe the idea in 1 sentence. Which belief, if false, kills it? [gates: 01]
2. Is there observed user behavior behind the idea yet, or is it a hunch? [gates: 01, 02]
3. What kind of project is it: a weekend experiment, a funded build, or a team that is still forming? [gates: 03, 09]
4. Will a native Apple client ship, and on which platforms: iPhone, iPad or Mac? [gates: 09]
5. Can the team reach customers or test users now? [gates: 02, 03]
6. For the first months, how many daily active users do you expect, how many actions does each one take in a day, and how many server requests does each kind of action make? [gates: 08]
7. Which repository holds the work, and who owns the release rhythm? [gates: all]

**Skip heuristics:**

- Include 09 only when answer 4 names a platform, and then run the planner with `--include 09`: it leaves a conditional phase out without that flag.
- Skip 02 and 03 together, and only when the core flow is trivial or already tested with real users.
- Never skip 01 while the idea has no behavioral evidence.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Riskiest assumption and MVP scope | product | `product-lead`, `opus` | `book-lean-startup`, `product-requirements` | `docs/PRODUCT.md`, `docs/EXPERIMENTS.md` | artifact | `test -s docs/PRODUCT.md && grep -qi 'threshold' docs/EXPERIMENTS.md` | | | always |
| 02 | Core flow prototype and session script | design | `designer`, `opus` | `book-lean-ux`, `book-continuous-discovery` | `docs/DESIGN.md`, `docs/EXPERIMENTS.md` | artifact | `test -s docs/DESIGN.md && grep -qi 'session script' docs/EXPERIMENTS.md` | 01 | operator: Confirm the target problem, riskiest assumption and MVP boundary in docs/PRODUCT.md? Does docs/EXPERIMENTS.md hold a go-on verdict for the phase 01 experiment, or did the intake show behavioral evidence? | always |
| 03 | Prototype session verdict | design | `designer`, `opus` | `book-lean-ux`, `book-continuous-discovery` | `docs/EXPERIMENTS.md` | artifact | `grep -q 'Prototype verdict: holds' docs/EXPERIMENTS.md` | 02 | operator: Are the notes of real user sessions on the prototype in docs/EXPERIMENTS.md? | always |
| 04 | Clean architecture boundaries | general | `staff-engineer`, `opus` | `book-clean-architecture`, `architecture-review` | `docs/ARCHITECTURE.md` | artifact | `test -s docs/ARCHITECTURE.md` | 03 | operator: Does docs/EXPERIMENTS.md hold a go-on verdict for the phase 01 experiment, or did the intake show behavioral evidence? | always |
| 05 | Domain language and contexts | ddd | `ddd-decompose`, `opus` | `ddd-understand`, `ddd-decompose` | `docs/app/05-domain.md` | artifact | `test -s docs/app/05-domain.md` | 04 | | always |
| 06 | Tested implementation plan and core slice | general | `staff-engineer`, `opus` | `tdd`, `complexity-sweep`, `create-plan` | `docs/TESTING.md` | scope | `{repo_check}` | 05 | | always |
| 07 | Engineering habits and test oracle audit | general | `qa-engineer`, `sonnet` | `book-pragmatic-programmer`, `test-oracle-audit` | `docs/app/07-habits.md` | scope | `{repo_check}` | 06 | | always |
| 08 | Scale and data-layer design | general | `staff-engineer`, `opus` | `system-design`, `book-ddia-systems` | `docs/app/08-scale.md` | artifact | `test -s docs/app/08-scale.md` | 05 | | always |
| 09 | Native Apple HIG pass | apple | `apple-platform-developer`, `opus` | `apple-hig-guide` | `docs/app/09-apple-hig.md` | scope | `{repo_check}` | 03 | | target includes iPhone, iPad or Mac |
| 10 | Appetite cut and ship scope | product | `product-lead`, `opus` | `book-37signals-way` | `docs/STRATEGY.md` | artifact | `test -s docs/STRATEGY.md` | 07, 08, 09 | | always |
| 11 | Hidden-complexity sweep | general | `staff-engineer`, `opus` | `book-software-design-philosophy`, `codebase-design` | `docs/TECH-DEBT.md` | artifact | `{repo_check}` | 10 | | always |

## Phase briefs

### 01: Riskiest assumption and MVP scope
- Purpose: Rank the risky beliefs by how badly the product fails if each is wrong, choose the cheapest experiment that can disprove the top one, and set the first-release boundary.
- Rule: Count only observed behavior as evidence, and fix the pass threshold before the experiment starts. The operator runs the experiment and writes its verdict in `docs/EXPERIMENTS.md`.
- Done when: `docs/PRODUCT.md` holds the vision and the first-release scope, and `docs/EXPERIMENTS.md` holds 1 experiment card with its threshold and decision rule.

### 02: Core flow prototype and session script
- Purpose: Turn the core flow into a prototype that looks real, and write a session script and an empty note grid for real users.
- Rule: No worker acts as a user or contacts anyone. Start only when the phase 01 card has a go-on verdict, or the intake records behavioral evidence.
- Done when: `docs/DESIGN.md` holds the flow direction and `docs/EXPERIMENTS.md` holds the session script and the note grid.

### 03: Prototype session verdict
- Purpose: Score the operator's notes from real user sessions and record the verdict.
- Rule: Score only notes from real sessions. No worker acts as a user. The verdict is 1 line, `Prototype verdict: holds`, `Prototype verdict: rework` or `Prototype verdict: back to 01`.
- Done when: `docs/EXPERIMENTS.md` holds the filled note grid and `Prototype verdict: holds`. On rework or back to 01, report the verdict to the orchestrator and do not finish the phase.

### 04: Clean architecture boundaries
- Purpose: Arrange the layers so every source dependency points at the business rules.
- Rule: Start only when the phase 01 card has a go-on verdict, or the intake records behavioral evidence. The business rules import no web framework, database driver or UI library.
- Done when: `docs/ARCHITECTURE.md` holds the system context, the layer map and a violation table with owner and priority.

### 05: Domain language and contexts
- Purpose: Agree the vocabulary, split the model where a word changes meaning, and name the core domain.
- Rule: Names in code follow the agreed vocabulary.
- Done when: `docs/app/05-domain.md` holds a context map and a vocabulary table with the columns Term, Meaning and Name in code.

### 06: Tested implementation plan and core slice
- Purpose: Plan the build and deliver 1 thin slice through every layer, with unit tests of the core use cases.
- Rule: The core use-case tests run with no database, server or framework present.
- Done when: `docs/TESTING.md` holds the test strategy and the protected modules, and `{repo_check}` passes.

### 07: Engineering habits and test oracle audit
- Purpose: Set the merge checks and the policy for hacks, and audit that each test fails on a fault you can name.
- Rule: Every habit rule is backed by an existing lint or CI check.
- Done when: `docs/app/07-habits.md` holds the merge checks, the hack policy and the audit result, and `{repo_check}` passes.

### 08: Scale and data-layer design
- Purpose: Estimate actions per second, then average load, peak load and storage from the intake numbers and the requests each kind of action makes, and choose the storage.
- Rule: Convert actions to requests with a counted or measured requests-per-action figure. Add a cache, a queue or a replica only when a number from this phase calls for it.
- Done when: `docs/app/08-scale.md` holds the estimate, the storage choice and each deferred scaling step with its trigger.

### 09: Native Apple HIG pass
- Purpose: Review the key screens of each native client that ships, iPhone, iPad or Mac, against the conventions of that platform.
- Rule: Use the checks of the platform under review. Each departure from the conventions has an approved reason.
- Done when: `docs/app/09-apple-hig.md` rates each finding from 0 to 4 with its fix, and `{repo_check}` passes.

### 10: Appetite cut and ship scope
- Purpose: Fix the time budget of the next release and cut the scope to fit it.
- Rule: The time stays fixed. Unfinished work does not roll over by default. A phase 09 finding rated 4 stays in the ship scope.
- Done when: `docs/STRATEGY.md` holds the not-doing list and the shaped next feature.

### 11: Hidden-complexity sweep
- Purpose: Find shallow modules, pass-through methods and knowledge that leaks across boundaries, and propose merges that make modules deeper.
- Rule: Record each proposal. This phase changes no code.
- Done when: `docs/TECH-DEBT.md` lists each design smell with owner and priority, and `{repo_check}` passes.
