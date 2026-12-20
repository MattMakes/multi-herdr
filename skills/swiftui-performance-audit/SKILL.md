---
name: swiftui-performance-audit
description: Audit and improve SwiftUI runtime performance from code review and architecture. Use for requests to diagnose slow rendering, janky scrolling, high CPU/memory usage, excessive view updates, or layout thrash in SwiftUI apps, and to record and read an Instruments trace when code review alone is insufficient.
---

# SwiftUI Performance Audit

## Quick start

Use this skill to diagnose SwiftUI performance issues from code first, then record profiling evidence yourself when code review alone cannot explain the symptoms.

To message the orchestrator anywhere below, run `horch tell orchestrator "<message>"`.

## Workflow

Run the numbered sections in order: 1 Intake, 2 Code-First Review, 3 Record Runtime Evidence (only when code review does not explain the symptom), 4 Analyze and Diagnose, 5 Remediate, 6 Verify. Then write the Outputs with `references/report-template.md`.

## 1. Intake

Collect:
- Target view or feature code.
- Symptoms and exact reproduction steps.
- Data flow: `@State`, `@Binding`, environment dependencies, and observable models.
- Whether the issue shows up on device or simulator, and whether it was observed in Debug or Release.

Classify the issue from the task and the code. If the task does not say, message the orchestrator:
- CPU spike or battery drain
- Janky scrolling or dropped frames
- High memory or image pressure
- Hangs or unresponsive interactions
- Excessive or unexpectedly broad view updates

If the code is not available, message the orchestrator for the smallest useful slice: target view, data flow, reproduction steps, and deployment target. Wait for it before section 2.

For the full profiling intake checklist, read `references/profiling-intake.md`.

## 2. Code-First Review

Focus on:
- Invalidation storms from broad observation or environment reads.
- Unstable identity in lists and `ForEach`.
- Heavy derived work in `body` or view builders.
- Layout thrash from complex hierarchies, `GeometryReader`, or preference chains.
- Large image decode or resize work on the main thread.
- Animation or transition work applied too broadly.

Use `references/code-smells.md` for the detailed smell catalog and fix guidance.

Provide:
- Likely root causes with code references.
- Suggested fixes and refactors.
- If needed, a minimal repro or instrumentation suggestion.

## 3. Record Runtime Evidence

If code review does not explain the issue, record a trace yourself:
- Build the app (Release when possible) and boot a simulator, or use the device the task names.
- Run `xcrun xctrace record --template SwiftUI --device <name|UDID> --time-limit 15s --output <dir>/before.trace --launch -- <path to .app>`, or `--attach <pid|name>` for a running app.
- Drive the exact interaction during the capture. Note the device, OS and build configuration.
- Read the trace with `xcrun xctrace export --input <trace> --toc`, then export the SwiftUI and Time Profiler tables you need with `--xpath`.

If you cannot record (no Xcode, no simulator or device, or the interaction needs a person), message the orchestrator with the exact capture you need. Do not guess at runtime causes.

Use `references/profiling-intake.md` for the exact checklist and collection steps.

## 4. Analyze and Diagnose

- Map the evidence to the most likely category: invalidation, identity churn, layout thrash, main-thread work, image cost, or animation cost.
- Prioritize problems by impact, not by how easy they are to explain.
- Distinguish code-level suspicion from trace-backed evidence.
- Call out when profiling is still insufficient and what additional evidence would reduce uncertainty.

Read the Apple-session summary that matches the evidence:
- Hangs or unresponsive interactions: `references/understanding-hangs-in-your-app.md` (main-thread work and the run loop).
- A trace shows updates but not why: `references/optimizing-swiftui-performance-instruments.md` (Cause & Effect Graph workflow).
- Long view body updates or frequent updates in the SwiftUI timeline lanes: `references/understanding-improving-swiftui-performance.md`.
- Suspected dependency fan-out, slow view initialization or list identity churn: `references/demystify-swiftui-performance-wwdc23.md`.

## 5. Remediate

Apply targeted fixes:
- Narrow state scope and reduce broad observation fan-out.
- Stabilize identities for `ForEach` and lists.
- Move heavy work out of `body` into derived state updated from inputs, model-layer precomputation, memoized helpers, or background preprocessing. Use `@State` only for view-owned state, not as an ad hoc cache for arbitrary computation.
- Use `equatable()` only when equality is cheaper than recomputing the subtree and the inputs are truly value-semantic.
- Downsample images before rendering.
- Reduce layout complexity or use fixed sizing where possible.

Use `references/code-smells.md` for examples, Observation-specific fan-out guidance, and remediation patterns.

## 6. Verify

Re-record the same capture after the fix and compare it with the baseline trace.
Summarize the delta (CPU, frame drops, memory peak).

Record the baseline twice to see the run-to-run spread. The fix passes when the metric of the reported symptom improves by more than that spread, and no other metric gets worse by more than it, on the same device, OS and build configuration.

If you cannot re-record after the fix, mark each fix "not verified at runtime" in the report, and message the orchestrator with the exact capture that would verify it.

## Outputs

Provide:
- A short metrics table (before/after if available).
- Top issues (ordered by impact).
- Proposed fixes with estimated effort.

Use `references/report-template.md` when formatting the final audit.

## References

- Profiling intake and collection checklist: `references/profiling-intake.md`
- Common code smells and remediation patterns: `references/code-smells.md`
- Audit output template: `references/report-template.md`
- Optimizing SwiftUI performance with Instruments: `references/optimizing-swiftui-performance-instruments.md`
- Understanding and improving SwiftUI performance: `references/understanding-improving-swiftui-performance.md`
- Understanding hangs in your app: `references/understanding-hangs-in-your-app.md`
- Demystify SwiftUI performance (WWDC23): `references/demystify-swiftui-performance-wwdc23.md`
