---
name: pre-flight
description: Use before executing a plan to verify wiring, contracts, preservation, configuration, and prerequisites against source.
---

# Pre Flight

Goal: before anyone builds from a plan, check the plan against the actual repository and say, per task, whether it is CLEAR to build or on HOLD.

Pre-flight reads the plan and the source. It does not build or execute the plan: run a command only to confirm that a path, tool, or dependency exists.

Done when: the report holds a verdict or an inapplicable reason for each of the 6 categories, each gap has a source or plan reference and its correction, each task has CLEAR or HOLD, and each open question is sent or recorded.

1. Read the complete plan, design, acceptance checks, and relevant original implementation. The task brief names the plan; follow its links for the rest. Record a missing input as a gap in the report and continue. "Original implementation" applies only when the plan changes or replaces existing code. Confirm paths, tools, and dependencies exist or are explicitly created by a task.
2. Review these categories, recording evidence and marking inapplicable categories with a reason. One piece of evidence is a row such as: plan section 3.2, `src/routes.ts:41`, "no task registers the new route", FAIL.
   - Wiring: for each thing the plan adds or changes, trace interface or exported API to implementation, construction/registration, entry point, and consumer. A link the plan does not create is a gap.
   - Preservation: validation, error handling, retries, concurrency, transactions, and side effects survive unless a change is authorized.
   - Contracts: methods, routes, schemas, required fields, serialization, status codes, CLI behavior, and authentication remain compatible or have an explicit migration.
   - Configuration: precedence, feature flags, middleware, startup/health behavior, and duplicate settings are accounted for.
   - Domain values: meaningful defaults, thresholds, cache TTLs, indicators, and retry counts are preserved or deliberately changed.
   - Credentials: runtime source, access method, expiration/rotation, certificates, and proxy requirements remain supported; never copy credential values into artifacts.
3. Check that local startup and representative integration checks are specified for services. For rewrites, distinguish runtime parity evidence from static inference: say which the plan rests on, and do not collect runtime evidence yourself. Missing external access is an evidence gap, not proof of failure.
4. Verify every requirement maps to an executable check with an expected result. Flag checks that only assert a file exists when runtime wiring is what matters.
5. Write the report to the path the brief gives, else `ai_docs/reports/YYYY-MM-DD-pre-flight-report.md`, with PASS/WARN/FAIL per category and per gap from steps 3 and 4, precise source/plan references, and the correction needed for each gap.

Verdicts:

- FAIL: executing the plan as written would break or silently drop something.
- WARN: evidence is missing or the risk is unproven, which includes an external-access gap. The report names the missing evidence. WARN does not block CLEAR.
- PASS: each item was checked against source and its reference is recorded.

Corrections are edits to the plan text, never to source code. Correct a gap yourself when the source has exactly one right answer (a wrong path, a missing registration step, a check with no expected result) and the brief gives you that part of the plan. A fix that chooses between behaviors or changes what a consumer sees is a question: see Worker coordination. If you corrected anything, repeat steps 2 to 4 once for each changed plan section and update its verdict in the report. Do not loop a third time; report what remains.

End the report with one line per task: HOLD if a FAIL touches it, else CLEAR.

## Worker coordination

Follow the assigned brief and repository instructions. Who gave you the task is who you ask: in a horch fleet that is the orchestrator, the agent that assigned it. For a material ambiguity, a missing prerequisite, or an unresolved contract decision, ask once with a concise question, your recommendation, the evidence, and the affected task, for example `horch tell orchestrator "<message>"` (form: `horch tell --help`). Continue independent work and block only the dependent action. With nobody to ask, or if messaging is unavailable, record the question in your result (your final reply and the report) and continue. Do not wait on an interactive human prompt or add routine approval checkpoints when the work is already authorized.
