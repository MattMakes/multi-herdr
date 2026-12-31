# Reviews: `critique`, `audit`, `polish`

## Severity

Every finding in a critique or an audit has one severity:

| Level | Meaning |
|---|---|
| P0 | The user cannot finish a task. |
| P1 | A major problem, or a failure of WCAG AA. |
| P2 | A real problem with a workaround. |
| P3 | A minor issue or a refinement. |

Give each finding an id (`F1`, `F2`, ...) that stays the same within one report.

## Scores

A critique heuristic and an audit area get the same 0-4 score, set by the worst finding you filed under it:

| Score | Worst finding under it |
|---|---|
| 4 | none |
| 3 | P3 |
| 2 | P2 |
| 1 | P1 |
| 0 | P0 |

## Rating bands

Compute the percentage: total / maximum x 100. Then:

| Percentage | Band |
|---|---|
| 90 or more | Excellent |
| 70 to under 90 | Good |
| 50 to under 70 | Acceptable |
| 30 to under 50 | Poor |
| under 30 | Critical |

Worked examples:

| Critique /40 | Audit /20 | Band |
|---|---|---|
| 37 | 19 | Excellent |
| 30 | 15 | Good |
| 22 | 11 | Acceptable |
| 15 | 7 | Poor |
| 8 | 3 | Critical |

A critique with 2 heuristics marked `n/a` and 24 points over the other 8 reads 24/32. That is 75 percent, so the band is Good.

## `critique`

1. **Choose a single, stable thing to review.** Prefer the file path over a localhost address. If the request cannot be narrowed to one page, one component or one file, still deliver the report, but do not save it. Explain that history is kept only for reviews of one page, component or file.
2. **Apply the ignore list.** If `.ui-refine/ignore.md` exists, drop the known false positives it lists.
3. **Assessment A, the design review.** Give every one of the ten usability heuristics by Nielsen a score on the 0-4 scale (see **Scores**):
   1. The interface keeps people informed of what is happening now
   2. The wording and conventions fit the user's world, not the system's
   3. People can undo, cancel and back out with ease
   4. The same words and actions mean the same thing, and platform norms hold
   5. The design stops mistakes before they happen
   6. Options stay visible, so people need not remember them
   7. Shortcuts speed up experts without blocking newcomers
   8. Only relevant content shows, with no visual noise
   9. Help with recognizing, diagnosing and recovering from errors
   10. Help and documentation

   Also judge: how specific the design is to this product, cognitive load, the emotional arc of the visit, and walk-throughs as 2 or 3 personas from `PRODUCT.md`.
4. **Assessment B, the evidence pass.** Inspect the rendered page (`SKILL.md` section 5) and check the target by hand against the avoid list in `references/quality-floor.md`.
5. **Order.** Finish assessment A before you merge any finding of assessment B, so evidence does not bend judgment. Run A, then B, yourself in this context.
6. **Not applicable.** A Persuade or Experience surface can make a heuristic irrelevant, such as heuristic 10 on an art showcase. Score it `n/a` and give the reason in one line. Each `n/a` takes 4 points off the maximum, and the band uses that smaller maximum.

### Critique report layout

1. Method line: say that A and B ran one after the other in a single context.
2. Score table: each heuristic with its score or `n/a`, then `total / maximum` and the band.
3. Verdict: does the design feel made for this product, or could it belong to any product?
4. Overall impression, in a short paragraph.
5. 2 or 3 strengths.
6. 3 to 5 priority issues. Each has its finding id, its severity and the sub-command that fixes it.
7. Persona red flags.
8. Minor notes.
9. Provocative questions about the design.
10. A table of every finding: id, severity, location, issue, sub-command.
11. Run notes: what did not run and why (for example, no browser tool).
12. Finish by asking the user between 2 and 4 specific questions, each with 2 or 3 options. Or write one line that says why you skipped the questions.

## `audit`

The audit documents issues. It fixes nothing.

Score 5 areas from 0 to 4 (see **Scores**), total out of 20:

| Area | What you check |
|---|---|
| Implementation | Sound markup and code, correct semantics, no fragile hacks |
| Responsiveness | Behavior from phone to wide desktop, no overflow, usable touch targets |
| Theming | Color and theme tokens used consistently, dark mode included |
| Performance | Load and render speed, image weight, layout shift, heavy scripts |
| Accessibility | Keyboard paths, screen reader labels, contrast, motion settings |

Right-to-left: on a page that declares `dir="rtl"`, a physical `left` or `right` property is a reason to look at the rendered result. Flag it only when the rendering is wrong. On a page with no right-to-left declaration, do not flag these properties.

### Audit report layout

1. The score table, the total out of 20 and the band.
2. Every issue: severity, location, category, impact on the user, the standard it breaks, and the sub-command that fixes it.
3. Systemic patterns: problems that repeat across files.
4. Positive findings.
5. A ranked list of actions. When the list recommends any fix, its last step is `polish`.

On a native project, use the audit rules in `references/native.md` instead of the browser checks.

## Saved history

Deliver the report in chat first. Then save a copy. Saving applies to a critique or an audit of one page, one component or one file. A critique saves its report body and a score record. An audit saves its report body only, for the user to read: it has no score record, and `polish` and the bare-call picks read only the critique record. A failed save gets one line in the reply. It never stops the reply.

Folder: `.ui-refine/` at the project root.

- `.ui-refine/critiques/<target-slug>.md`: the latest report body.
- `.ui-refine/critiques/<target-slug>.json`: the score record and its history.
- `.ui-refine/audits/<target-slug>.md`: the latest audit report.
- `.ui-refine/briefs/<target-slug>.md`: surface briefs.

Make the slug from the target path: lower case, each run of other characters replaced by `-`.

Score record (one entry per run, newest last, inside `history`):

```json
{
  "target": "src/pages/checkout.html",
  "history": [
    {
      "title": "Checkout page",
      "date": "2026-12-19",
      "scores": {"1": 3, "2": 4, "3": 2, "4": 3, "5": 2, "6": 3, "7": "n/a", "8": 4, "9": 3, "10": "n/a"},
      "not_applicable": [7, 10],
      "total": 24,
      "maximum": 32,
      "band": "Good",
      "severity_counts": {"P0": 0, "P1": 0, "P2": 2, "P3": 4},
      "fingerprint": "git blob id of the target file, local files only",
      "priority_issues": [{"id": "F1", "status": "open"}, {"id": "F2", "status": "open"}],
      "backlog": "open"
    }
  ]
}
```

Get the fingerprint from `git hash-object <file>`. Never add `-w`, so git stays read-only. Later, run the same command again: a different value means the file changed. Outside a git repository, omit the field and treat the saved backlog as current.

When an earlier entry exists for the same target:

- Give every finding of the earlier run one status, and show the statuses in the report:

  | Status | Meaning |
  |---|---|
  | `fixed` | Gone |
  | `partial` | Better, not gone |
  | `open` | No change |
  | `not checked` | This run could not tell |

- Show a one-line trend covering up to the 5 latest runs, for example `Trend: 18/40 Poor -> 26/40 Acceptable -> 24/32 Good`.

## `polish`

1. Read `DESIGN.md`. With no `DESIGN.md`, infer the system from the code and recommend `document` in your reply.
2. Classify each drift from the system:

   | Drift | Meaning |
   |---|---|
   | Missing token | A value that should be a token is hard-coded |
   | One-off | A component rebuilt locally instead of reused |
   | Conceptual mismatch | The element contradicts the system's intent |
   | Local defect | A bug in one place |

3. Read the latest saved critique for the target, if it is current:
   - It is current when its `backlog` is `open` and, for a local file, its fingerprint equals the file's content now.
   - If the file changed since the save, treat that backlog as closed and run an independent pass. Keep the history.
   - With no saved critique, run an independent pass.
4. Fix in this order:
   1. broken tasks and paths that some users cannot use;
   2. missing states;
   3. drift in flow and hierarchy;
   4. inconsistent visuals and motion;
   5. cleanup.
5. Verify at each supported size, using keyboard, pointer and touch input.
6. Update the saved record, if one exists. Mark each priority issue you cleared as `fixed`. Set `backlog` to `closed` only when every priority issue from that critique is cleared. If some remain, the backlog stays `open` for the next pass.

Example: a saved critique of a checkout page lists 3 priority issues. A polish pass fixes 2. The backlog stays open. The next pass clears the last one. Now the backlog closes.
