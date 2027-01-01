---
name: swiftui-performance-audit
description: Audit and improve SwiftUI runtime performance from code review and architecture. Use for requests to diagnose slow rendering, janky scrolling, high CPU/memory usage, excessive view updates, or layout thrash in SwiftUI apps, and to record and read an Instruments trace when code review alone is insufficient.
---

# SwiftUI Performance Audit

## Goal

Find the cause of a SwiftUI performance symptom from the code first, record an Instruments trace when the code does not explain it, fix the cause, and show with a before and an after trace that the reported metric improved by more than the run-to-run noise.

Apply the fixes yourself unless the task says audit only. In an audit-only task, skip sections 5 and 6 and report proposed fixes.

Done when:
- The symptom has 1 symptom class (section 1), and each finding has 1 cause category, a code reference or trace evidence, and a label that says which of the 2 it rests on.
- Each fix is applied and passes the rule of section 6, or is marked "not verified at runtime". In an audit-only task each fix is marked "proposed".
- The report follows `references/report-template.md` and is returned as the result of your task.

## When blocked

Whoever gave you the task is who you ask. Ask once, with the exact thing you need and your recommendation. In a horch fleet that is `horch tell orchestrator "<message>"`, and the answer arrives in your session. With nobody to ask, or with no answer, record the question in the report and continue with what you can still do. Each section says what that is.

Retry a failing command at most 2 times, each time with a change that the error message or `xcrun xctrace help` supports. After that the step is blocked.

## Workflow

Run the numbered sections in order: 1 Intake, 2 Code-First Review, 3 Record Runtime Evidence (when code review does not explain the symptom, and always before you change code), 4 Analyze and Diagnose, 5 Remediate, 6 Verify. Then write the Outputs with `references/report-template.md`.

## 1. Intake

Collect:
- Target view or feature code.
- Symptoms and exact reproduction steps.
- Data flow: `@State`, `@Binding`, environment dependencies, and observable models.
- Whether the issue shows up on device or simulator, and whether it was observed in Debug or Release.

Give the issue 1 symptom class, from the task and the code:
- CPU spike or battery drain
- Janky scrolling or dropped frames
- High memory or image pressure
- Hangs or unresponsive interactions
- Excessive or unexpectedly broad view updates

If neither the task nor the code says which, ask, and continue with the class that the code makes most likely, marked "assumed" in the report.

If the code is not available, ask for the smallest useful slice: target view, data flow, reproduction steps, and deployment target. Section 2 needs the code: with no answer, return that question as your result and stop.

Check: your notes hold the symptom class, the reproduction steps, the device or simulator and the build configuration, or list what is missing.

## 2. Code-First Review

Look for the 6 cause categories:
- Invalidation: storms from broad observation or environment reads.
- Identity churn: unstable identity in lists and `ForEach`.
- Main-thread work: heavy derived work in `body` or view builders.
- Layout thrash: complex hierarchies, `GeometryReader`, or preference chains.
- Image cost: large image decode or resize work on the main thread.
- Animation cost: animation or transition work applied too broadly.

Use `references/code-smells.md` for the detailed smell catalog and fix guidance.

Write down:
- Likely root causes with code references.
- The fix for each: you apply it in section 5, or propose it in an audit-only task.
- If needed, a minimal repro or instrumentation suggestion.

Check: each likely root cause cites a file and a line, or the review is marked inconclusive.

## 3. Record Runtime Evidence

Record in 2 cases:
- Diagnosis: code review does not explain the issue.
- Baseline: you will apply a fix. Record before you change any code, even when code review already explained the cause. Section 6 compares against the unfixed build, and after section 5 that build is gone.

The principle: capture the same interaction, on the same device, OS and build configuration, with SwiftUI update data and a time profile in one trace. The commands below are the current way to do that. Check them against `xcrun xctrace help` in your Xcode.

1. Build the app (Release when possible) and boot a simulator, or use the device the task names. Note the device, OS and build configuration.
2. Record twice, to `before-1.trace` and `before-2.trace`: `xcrun xctrace record --template SwiftUI --device <name|UDID> --time-limit 15s --output <dir>/before-1.trace --launch -- <path to .app>`, or `--attach <pid|name>` for a running app. Drive the exact interaction during each capture, and only that interaction. Check: both trace files exist.
3. List what a trace holds with `xcrun xctrace export --input <trace> --toc`. The output names each run and each table by its schema. Schema names differ between Xcode versions: take them from your own output.
4. Export each table you need with `--xpath` (`xcrun xctrace help export` gives the syntax). Get these numbers for the reproduced interaction:
   - main-thread CPU time, from the time profile table
   - hitch count or hitch time, from the hitches table
   - memory peak, when the trace has a memory or allocations table. Otherwise write "not captured"
   - the longest view body updates with their view names, from the SwiftUI update tables

   Check: your notes hold these numbers for both baseline traces, and the difference between the 2 runs for each number (the spread).

The Apple-session summaries of section 4 describe the Instruments window. From the command line, use the exported tables above, and check in the `--toc` output which of that data your trace holds.

If the template does not exist or a flag is refused, list the templates of your Xcode (`xcrun xctrace help` names the command), use the nearest one that includes a time profile, and name the substitution in the report.

If you cannot record (no Xcode, no simulator or device, or the interaction needs a person), or cannot get the numbers out of the export, ask with the exact capture or number you need. Do not guess at runtime causes. Continue with the code-level findings: each fix is then "not verified at runtime".

`references/profiling-intake.md` has the capture checklist: the artifacts to keep, when to capture more, and the common traps.

## 4. Analyze and Diagnose

- Map the evidence to the most likely cause category of section 2: invalidation, identity churn, layout thrash, main-thread work, image cost, or animation cost.
- Prioritize problems by impact, not by how easy they are to explain. For several causes at once, use the triage order of `references/code-smells.md`.
- Distinguish code-level suspicion from trace-backed evidence.
- Call out when profiling is still insufficient and what additional evidence would reduce uncertainty.

Read the Apple-session summary that matches the evidence:
- Hangs or unresponsive interactions: `references/understanding-hangs-in-your-app.md` (main-thread work and the run loop).
- A trace shows updates but not why: `references/optimizing-swiftui-performance-instruments.md` (Cause & Effect Graph workflow).
- Long view body updates or frequent updates in the SwiftUI timeline lanes: `references/understanding-improving-swiftui-performance.md`.
- Suspected dependency fan-out, slow view initialization or list identity churn: `references/demystify-swiftui-performance-wwdc23.md`.

Check: each problem has 1 cause category, an impact rank, and the label "code-level suspicion" or "trace-backed".

## 5. Remediate

Apply targeted fixes, in impact order. Before the first edit, the 2 baseline traces of section 3 must exist, or the report must say why they do not.
- Narrow state scope and reduce broad observation fan-out.
- Stabilize identities for `ForEach` and lists.
- Move heavy work out of `body` into derived state updated from inputs, model-layer precomputation, memoized helpers, or background preprocessing.
- Downsample images before rendering.
- Reduce layout complexity or use fixed sizing where possible.

Do not use `@State` as a cache for arbitrary computation, or `equatable()` as a blanket fix. The conditions for both, the examples and the Observation-specific fan-out guidance are in `references/code-smells.md`.

Check: each changed view maps to 1 ranked problem.

## 6. Verify

1. Record the same capture with the fixed build, to `after.trace`, on the same device, OS and build configuration as the baseline.
2. Read the same numbers as in section 3 and state the delta (CPU, frame drops, memory peak).
3. Apply the pass rule. The fix passes when the metric of the reported symptom improves by more than the spread between the 2 baseline runs, and no other metric gets worse by more than it, on the same device, OS and build configuration.

If the fix does not pass, return to section 4 with the new trace as evidence. After 2 fixes for the same problem that do not pass, stop, and report what you tried, the numbers, and whether you kept or reverted each change.

If you cannot re-record after the fix, mark each fix "not verified at runtime" in the report, and ask for the exact capture that would verify it.

## Outputs

Provide, in the format of `references/report-template.md`:
- A short metrics table (before/after if available), with the device, OS, build configuration and baseline spread.
- Top issues (ordered by impact).
- The fix for each issue, with its status ("applied and verified", "applied, not verified at runtime" or "proposed") and the estimated effort.
