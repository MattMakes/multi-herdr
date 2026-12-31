---
name: ui-redesign
description: Use when an existing website or app UI must look better without breaking it - auditing a current design, upgrading generic or dated screens, or extracting a design direction from a reference URL or screenshot - and the improvement must be proven with before/after screenshots.
---

# UI Redesign

Upgrade an existing interface in safe, reviewable steps, and prove each step with evidence. A redesign keeps what works (content, routes, behavior, brand, accessibility, analytics) and replaces what reads as generic or broken.

## When to use

- A user or plan asks to improve, modernize, restyle, or "de-slop" an existing site, page, or app screen.
- You must audit a current UI and produce a ranked fix list (read-only).
- You must extract a design direction from a reference URL or screenshot and apply it to an existing product.
- Not for: a greenfield build (use `ui-taste`), a new design system (use `design-system`), or a brand change (use `brand-identity`), where those skills are available.

## Inputs

- The target: repository paths or route list, and a way to run it locally (dev server command, static build) or a live URL.
- The mode, if stated: **preserve** (modernize inside the current brand) or **overhaul** (new visual language, same content and structure).
- Optional: a reference URL or screenshot to learn from, brand assets, a `design.md` or token file, known complaints.

**Who you ask.** The requester is whoever gave you the task: the user, or the orchestrator of an agent fleet. Questions and approvals go to the requester: ask once, with your recommendation, in chat or with the fleet's message command (for example `horch tell orchestrator "[<role>] QUESTION: ..."`, `<role>` being your own role name). With nobody to ask, record the question in your result and continue with the reversible choice. "The plan" and "the brief" mean the task text the requester gave you.

Where skills disagree: the `web-platform-guides` skill wins on platform API use and browser support, and `ui-taste` wins on look. If `web-platform-guides` is available, find the guide in its `references/index.md` before you replace or add a widget or effect.

## Workflow

1. **Classify the job.** Decide the mode (preserve or overhaul) and the scope (one page, or several pages that must share one system). If the mode is unclear and the answer changes the work, ask the requester once ("Preserve the brand or overhaul the visuals? I recommend <x> because <y>."). Continue the read-only steps (2 to 4) while you wait. With no answer when they are done, proceed in preserve mode, the reversible choice, and record the assumption in the report.
   Done when: mode and scope are written in your notes.
2. **Capture the baseline.** Run the project. Take screenshots of every target page at the fixed widths, light and dark if both exist (`references/evidence.md`). Record the commit, the commands, any console errors, and the build, test and lint results as they are before your first change. A failure that is already there goes in the report; do not fix it silently, and do not count it against an increment.
   Done when: a `before/` set exists, you can reproduce it with one command, and the build, test and lint status is recorded.
3. **Scan the code.** Record the framework, styling method, tokens, fonts, icon library, motion library, routes, and analytics hooks, each with `file:line`. List what must not change (`references/preservation.md`).
   Done when: the do-not-change list is written.
4. **Audit.** Score the current UI. If the `ui-taste` skill is available, use its rubric and anti-pattern searches. Otherwise use `references/audit-checklist.md`, which defines the fallback score and its hard gates. Record each finding with severity, evidence, and a one-line fix.
   Done when: every finding has evidence (a measurement, a `file:line`, or a screenshot name) and a baseline score exists.
5. **State the direction.** The audit says what is wrong; the direction says what the design should become. Write 3 to 5 sentences: what the product is for, the character to aim at, the stance on type, color and layout, and what stays from the current design. In preserve mode the direction is the current brand, sharpened. The direction is your decision, inside the mode and the do-not-change list; the requester decides the mode and approves deletions. If a reference was given, source the direction from it with `references/extraction.md`: run the safety and refusal checks first, then extract structure, type roles, color anchors, and rhythm. Never copy pixels, copy, or images.
   Done when: the direction is written and, with a reference, the diagnosis is written and the parts you will adopt are named.
6. **Plan increments.** Order the fixes by impact and risk (`references/audit-checklist.md`, fix priority). Group them into increments that each touch one concern and can be reverted alone. List the files each increment will modify, create, or delete; a deletion waits for approval (Rules).
   Done when: the plan lists increments, files, and the check for each, and each increment traces to the direction or to an audit finding.
7. **Apply one increment at a time.** Make the change with the existing stack. After each increment, run the checks of `references/preservation.md`, Increment discipline: build, tests and linters, re-render the affected pages, compare with the baseline, search for the do-not-change items. Commit each increment separately if you are allowed to commit.
   Done when: the increment's check passes and nothing on the do-not-change list moved.
8. **Prove the improvement.** Take the `after/` set at the same widths and states. Re-run the audit and record the new score. Write the report with before/after pairs, the score change, what changed, and what you left alone and why (`references/evidence.md`).
   Done when: every claimed improvement has a before/after pair or a measurement; no score axis (or checklist section) got worse; and, with a reference, the diff holds no image file from the source and none of its copy (search the diff for 3 distinctive phrases of the source text: 0 matches).

For a read-only audit, stop after step 4 (or 5) and deliver the report. Do not edit files.

When blocked:

- **The project does not build or run at the baseline.** Try the documented run command and one alternative (a static build or a live URL). If neither works, tell the requester the command and the error, and deliver the code-only audit (steps 3 and 4) with every screenshot check marked `not checked`.
- **An increment fails its check.** Revert it and re-plan it once. If the second attempt also fails, leave it reverted, list it in the report under "Deferred" with the failing check, and go on to the next increment.
- **No browser tool.** See `references/evidence.md`, Capture setup.

## Rules

- **Work inside the existing stack.** No framework, CSS-method, or component-library migration unless the plan says so. Check the dependency file before you add a library.
- **Do not break behavior.** Routes, URLs, anchor IDs, form field names and order, analytics events, auth, data fetching, and legal or consent text stay as they are unless the plan says otherwise.
- **Never delete silently.** No removal of files, routes, or component directories before the requester approves a file-level list (`references/preservation.md`, Non-destructive editing).
- **Preserve wins.** Do not regress focus states, alt text, keyboard paths, contrast, or performance. A redesign that lowers any measured score is not done.
- **Keep the content.** Visual modernization is not a copy rewrite. Fix only broken or clearly generated strings, and list each one in the report.
- **Small, reversible steps.** One concern per increment. A failed increment is reverted, never fixed forward (see "When blocked").
- **Shared system for multi-page work.** Pages of one product share one system; change it once and apply it everywhere (`references/preservation.md`, Multi-page products). The `design-system` skill covers creating a system file.
- **Evidence over claims.** "Looks better" is not a result. Each claim has a screenshot pair or a measurement.
- **Complete output.** Deliver every page and state in scope. No stubs, no "the rest follows the same pattern".

## Review checklist

- [ ] Mode and scope recorded; question asked only if the answer changed the work; any assumption recorded.
- [ ] Baseline screenshots at all fixed widths, with the reproduction command and the build, test and lint status.
- [ ] Do-not-change list written and still true at the end (routes, field names, analytics IDs, legal text).
- [ ] Every audit finding has evidence and a fix; the baseline score is recorded.
- [ ] Direction written; each increment traces to it or to a finding.
- [ ] Reference extraction (if any) passed the safety and refusal checks; the final diff holds no pixels, text, or images of the source.
- [ ] Each increment was built, tested, and compared before the next one started.
- [ ] After screenshots at the same widths and states; the new score is recorded and no axis or checklist section got worse.
- [ ] Report lists changes, kept items, deferred items, and checks that could not run.

## References

- `references/audit-checklist.md` - load for step 4 when `ui-taste` is not available (fallback score, hard gates), and for step 6 (fix priority).
- `references/preservation.md` - load for step 3 and before any increment that touches routes, forms, navigation, or shared styles.
- `references/extraction.md` - load in step 5, only when a reference URL or screenshot is given.
- `references/evidence.md` - load for steps 2 and 8: screenshot protocol, comparison, and the report template.
