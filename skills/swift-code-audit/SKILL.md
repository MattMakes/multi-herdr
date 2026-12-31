---
name: swift-code-audit
description: Run a broad read-only audit of an iOS or macOS Swift codebase (bugs, dead code, duplication, Swift concurrency, deprecated APIs, security, performance, SwiftUI quality) and write one numbered report with file:line-cited findings. Use for a "code audit", "comprehensive review", "find tech debt" or "what should I clean up" across a Swift project.
---

# Swift Code Audit

**Goal:** one report from which a reader can turn any finding into a task without opening the code again. No source file changes.

**Done when:** the report is at the given path, every item of the Quality bar holds, and the requester has the closing message.

**The requester** is whoever gave you this task (in an agent fleet, the orchestrator). Ask the requester once, with your recommendation. With nobody to ask, record the question in your result and continue.

## Operating rules

- **Read-only investigation, single deliverable.** Building is allowed; editing source is not. The output is one report at the path the requester gives you. If the task names no path, ask for one before you write; with nobody to ask, write the report into the notes folder of Step 1 and give that path in your result. Never write `CODE_AUDIT.md` into the repository root on your own.
- **Every finding cites `path/to/file.swift:LINE` (or a line range).** "Throughout the codebase" is never acceptable for a Critical or High item.
- **Severity is assigned conservatively.** Don't inflate. The Severity guide below is the only definition.
- **Verify before propagating.** Step 4 opens the cited lines of every Critical and High again; what you can't confirm there is demoted or dropped.
- **Group by root cause, not by occurrence.** If one missing `@MainActor` annotation triggers seven warnings, that's one finding listing the seven sites, not seven findings. If a root cause has many instances, list the top 5-10 specific examples plus a count of the rest.
- **Archived directories are excluded** (`Dead/` is a common name). Step 1 finds them.
- **When blocked** (a file you cannot read, a tool that fails): try at most twice, then go on, list the gap in §11 and name it in the closing message. For a failed build, see Step 2.

## Workflow

### Step 1 — Scope the codebase

First read the project's agent docs (`AGENTS.md`, `CLAUDE.md`) and README, if present. They usually flag central state files (e.g., `AppState.swift`), the main subsystems, and the "do not edit" or archive directories, which are the excluded ones.

Then measure. Repeat `-not -path "./<excluded dir>/*"` once per excluded directory:

```bash
find . -name "*.swift" -not -path "./.git/*" -not -path "*/Pods/*" -not -path "*/.build/*" -not -path "./<excluded dir>/*" | xargs wc -l 2>/dev/null | tail -1
find . -name "*.swift" -not -path "./.git/*" -not -path "./<excluded dir>/*" 2>/dev/null | wc -l
```

Count shader or kernel files (for example `*.metal`) the same way, if the app has any. Then identify the **hot-spot files** (largest LOC, central state):

```bash
find . -name "*.swift" -not -path "./.git/*" -not -path "./<excluded dir>/*" -exec wc -l {} \; | sort -rn | head -10
```

Make a notes folder outside the repository (`mktemp -d`) and write `scope.md` in it.

**Check:** `scope.md` holds the file count, the line count, the hot-spot files and the excluded directories.

### Step 2 — Capture compiler ground truth

Goal: one complete, deduplicated list of the compiler warnings from a full (not incremental) build. It is the canonical input for the concurrency and deprecation findings, so you never *guess* whether a warning exists.

Prefer a build tool in your tool list that returns structured diagnostics (for example `build_sim`, or `swift_package_build` for a Swift package, of the MobileBuildMCP server; the second needs its `swift-package` workflow). If there is none, or the call fails with a connection error, use `xcodebuild`:

```bash
xcodebuild -project <Project>.xcodeproj -scheme '<scheme>' -configuration Debug build 2>&1 \
  | grep -E "warning:" | sort -u
```

`xcodebuild -list` prints the schemes; pick the app's development scheme. Use `-workspace` in place of `-project` when the project has a workspace, and `swift build` for a pure Swift package. Check a flag you are unsure of with `xcodebuild -help`.

Deduplicate (multi-target compilation produces duplicates) and bucket by root cause. If the build is incremental (returned in <2s), it likely skipped most files. Run `clean build` to get a complete warning set.

**Check:** `warnings.md` in the notes folder holds the deduplicated list from a complete build, or the build failure below is recorded.

If the project does not build, message the requester with the first error and audit without the warning list. Write in §11: "Compiler warnings: not captured. The build failed at `path:line`: <first error>." Pass A then works from source reading only. Mark each of its concurrency findings "(from source, no compiler warning)", and do not rate one High only because it would become an error in a future Swift mode.

### Step 3 — Run the three passes, one after another

Do the passes yourself, in this order. Each pass has a focused checklist in `references/pass-checklists.md`. Before Pass A, collect the facts in the table "Project facts to collect" at the end of that file and add them to `scope.md`. A `{NAME}` in a checklist stands for one of those facts; you do not write out a filled checklist. For each pass, read its checklist and the sources for that pass, then write its findings to its own file in the notes folder: `pass-a.md`, `pass-b.md`, `pass-c.md`. Start a pass only when the file of the pass before it exists. Write each file even for a small project or a fast review, because Step 4 and the report are built from them.

- **Pass A — Concurrency & API modernity.** Input: the warnings captured in Step 2.
- **Pass B — Dead code, duplication, refactor candidates.** Input: the hot-spot list and any known-stale files from the project docs.
- **Pass C — Bugs, logic errors, security, performance, SwiftUI.** Input: the hot-spot list and any subsystems the task calls out (camera pipeline, IAP, API client, etc.).

Every pass records findings in the per-finding template of Step 5, with a plain `### <short title>` heading: Step 5 assigns the `N.M` number.

A pass is complete when every hot-spot file was read in full, every checklist item was searched across the non-excluded source or noted as not applicable to this app, and every area you did not cover is noted for §11. Report what you find: do not pad, and do not stop at a count.

**Check:** the 3 pass files exist, with every finding in the per-finding template.

### Step 4 — Verify the Critical findings

When the 3 pass files exist and before you write the report, print the cited range of each Critical and High finding again, with `sed -n '<from>,<to>p' <file>`. The first read does not count, because a range or a claim can be wrong in the pass file. **For every Critical finding**, compare the printed lines and confirm:

- The code matches what the pass recorded.
- The impact claim is real (e.g., if a finding says "memory corruption," is the buffer actually undersized? Trace the math.).
- The recommended fix is sensible.

Demote or drop items that don't pan out. **Never propagate a Critical you haven't personally verified.**

For every High finding, confirm that the printed lines exist and show the problem. Correct a wrong range, and demote a High whose lines do not show the problem.

**Check:** `verified.md` in the notes folder holds 1 line for each Critical and High finding: its `path:line`, and `confirmed`, `corrected`, `demoted` or `dropped` with the reason. Build the report from the pass files and `verified.md`.

### Step 5 — Synthesize the report

Use the skeleton in `references/report-template.md`. Every heading carries its number, because readers file follow-up tasks like "fix §5.4". The numbering rules:

- **Top-level sections are numbered `## 1.` through `## 12.`**, exactly as listed below, in this order. A section with no findings keeps its heading over `_No findings._`.
- **Every finding is a numbered subsection** `### N.M <short title>` where `N` is the parent section number and `M` increments from 1. Example: `### 5.1 Force-unwrap on Bundle.main.url`.
- **Numbers are stable across edits.** If a finding is removed during revision, leave the number and write `_REMOVED: <reason>_` as the body. Do not renumber the survivors.
- **Executive summary items** (§1) are an ordered list; each has a severity tag and its finding's number (e.g., "**[Critical] Force-unwrap on Bundle.main.url** - §5.1 - `path:line`").
- **Verification entries** (§12) reference findings by their subsection number, e.g., `- **§5.1** - open \`path\`, lines 42-47.`.

Top-level sections, in order:

1. **Executive summary** - the 5-10 highest-impact findings, one line each.
2. **Quick wins** - ≤30-minute fixes (delete stale files, remove debug `print`s, fix unused-let warnings, add accessibility labels). Each is a one-line pointer to a numbered finding in §3-9, with its §N.M. Never record a finding only here.
3. **Concurrency**
4. **API modernity** — deprecations, replacements available at the deployment target
5. **Bugs / logic errors**
6. **Security**
7. **Performance**
8. **SwiftUI / UI**
9. **Dead code / duplication / refactor**
10. **Cross-cutting recommendations** — patterns worth applying repo-wide
11. **What was NOT audited** — explicit out-of-scope list
12. **Verification** — for each Critical/High, the exact lines that prove the claim

Per-finding template:

```markdown
### N.M <short title>
- **Location:** `path/to/file.swift:LINE-LINE`
- **What:** <observed problem in one sentence>
- **Why:** <impact / why it matters>
- **Action:** <recommended fix; no code, reference patterns>
- **Severity:** Critical | High | Medium | Low
```

## Severity guide

- **Critical** - Likely to cause crashes, data loss, memory corruption, security exposure, or shipping the wrong server URL to production.
- **High** — Real bug a user can hit; compiler warning that will become an error in a future Swift mode; a deprecated API that's actively being removed; an architectural concurrency issue.
- **Medium** — Performance / quality issue; refactor candidate; missing modernization with no functional bug.
- **Low** — Naming, cosmetic, code style, single-occurrence cleanup.

## Quality bar (final check before delivering)

- [ ] Every top-level section is numbered `## 1.` through `## 12.` and every finding is `### N.M <title>`.
- [ ] Executive summary, Quick wins and Verification entries reference findings by §N.M; no `<N.M>` placeholders survived.
- [ ] Every Critical and High finding has an exact line range.
- [ ] Concurrency findings cross-reference the actual Step-2 warning list, or §11 states that the build failed.
- [ ] Every Critical and High finding has its line in `verified.md` and its entry in §12.
- [ ] Findings are grouped by root cause.
- [ ] The "What was NOT audited" section is explicit.
- [ ] No code is included in the report itself — recommendations describe patterns, not implementations.
- [ ] Any single finding can become a separate task without re-explaining context.

When the report is written, send the requester the closing message: its path, the finding counts per severity, and the top 3 items.

## What this skill does NOT cover

- **Algorithmic correctness of Metal kernels / domain-specific code.** Surface obvious issues only.
- **Build settings, scheme configuration, Xcode project structure.** Beyond what's visible in shared schemes.
- **Third-party dependency internals.** SPM / CocoaPods packages are treated as black boxes.
- **Test coverage assessment.** A quick scan of test targets is fine; deep test review is separate work.
- **Localization correctness.** The audit can note untranslated strings but not assess wording.
- **Performance profiling.** The audit identifies *potential* hot paths but doesn't record Instruments traces. Recommend a profiling follow-up in §10 (the `swiftui-performance-audit` skill does it, where it is installed); do not profile here.
