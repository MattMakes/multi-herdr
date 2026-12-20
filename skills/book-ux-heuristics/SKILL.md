---
name: book-ux-heuristics
description: Use when a page, a multi-step journey or an app needs a usability review, when users get lost or give up, when a form has low completion or menus and labels confuse, when a sign-up, payment, consent or cancellation journey needs an ethics check, or when a product heads into new languages and markets. Gives each issue a 0-4 severity, the interface a 0-10 score and the change list that reaches 10.
---

# Usability heuristics review

Our own skills and the project's rules win when this book says something else.

This skill is advice in text form. Inspect the evidence the task provides:
screenshots, descriptions, markup, code or a running product. Change nothing in
it. A check that needs a scanner, a screen reader or a live session that you
cannot run is `not checked`, never passed.

## Before you score

1. Get evidence of the interface: a screenshot, a written description, markup,
   or access to the running product. When you have none, ask the orchestrator
   for screenshots or an outline of the key user task:
   `horch tell orchestrator "[<role>] QUESTION: ..."`. Give no score until
   evidence arrives, since a number without evidence has no value.
2. Infer who uses the product and what they try to do on this screen. When
   you cannot infer it, ask the orchestrator in the same way.
3. If you see only part of a flow, score only that part. Name each screen or
   step you could not assess.

## Workflow

1. **Quick pass.** Answer the 10 questions in
   `references/quick-diagnostic.md`. Each "no" becomes at least 1 problem.
2. **Self-evidence and wording.** Look for anything that forces a reader to
   decode it. See `references/self-evidence-and-orientation.md`.
3. **Orientation.** Run the trunk test (same file) on an inner page.
4. **Full inspection** when the user wants depth: walk the 10 Nielsen areas in
   `references/nielsen-heuristics.md`, about 5 checks each.
5. **Deceptive design.** Always run `references/deceptive-design.md` on
   sign-up, plan, payment, consent, data-sharing and cancellation journeys.
6. **Accessibility.** Always check essential access on core flows: keyboard
   operation, visible focus, programmatic names and errors in text. Run the
   whole baseline in `references/accessibility.md` when asked, or when a
   barrier shows.
7. **Localization** for products aimed at more than one language or market:
   `references/localization.md`.
8. **Rate and score.** Give each problem 1 severity and compute the score with
   `references/severity-and-score.md`.
9. **Report** in the format below. Write the long inspection record of
   `references/inspection-record.md` only when the user asks for it.

## Severity (summary)

| Level | Meaning | Action |
|---|---|---|
| 0 | Taste only, not a usability problem | None |
| 1 | Small cosmetic irritation | Fix when there is time |
| 2 | Slows people or annoys them | Plan a fix |
| 3 | Many people fail the task | Fix soon |
| 4 | Nobody, or a whole affected group, can finish the task | Fix now |

Pick the level from 3 factors: how many people meet it, how much damage it
does to them, and whether it is a one-off hurdle or a cost on every visit.
Rate a blocker by the group it shuts out, such as screen reader users, however
small. Every problem gets exactly 1 level.

## Score (summary)

Start at 10. For each broken rule with a confirmed problem, from any pass,
deduct 2 when its worst problem is level 3 or 4 and 1 when it is level 1 or 2.
Floor at 0. Then apply the caps: an open level 4 problem holds the score at 5
or lower; an open level 3 problem, or an unknown quick-pass question or
essential access check, holds it at 8 or lower. Details and bands:
`references/severity-and-score.md`.

## Report format

Every review states all 3 parts, in this order:

1. **Score now: N/10**, with 1 sentence on why, and every unknown or
   unchecked item.
2. **Worst problems first.** Level 4, then level 3. For each: where it occurs,
   the rule it breaks, its level, and a specific fix.
3. **Path to 10.** The concrete change list that lifts the score to 10. Put
   cheap, high-value fixes (quick wins) near the top of the remaining items.

Then list the level 1 and 2 problems, each with location, rule, level and fix.

## Ethical limit of each fix

When a fix makes text plainer or shorter, cuts steps, or renames labels, also
say where that fix must stop:

- Simpler wording may never disguise bad terms.
- Shorter copy may never omit price, conditions or data-use notices.
- Never add steps whose purpose is to make leaving harder.
- Navigation labels must match what is really behind them, and never steer
  people toward promotional pages.

Never recommend a deceptive tactic, even when the goal is more sign-ups, more
retention or more revenue. Decline, name the tactic, and offer an honest
design. Example: a marketer wants the newsletter opt-out to read like an
admission of wanting to stay ignorant. Refuse that wording, call it
guilt-based manipulation (confirmshaming), and offer "Not now" styled with the
same weight as "Subscribe".

## When two rules conflict

Use `references/rule-conflicts.md`. Short form: name both rules, explain the
clash, weigh the situation, search for a design that satisfies both, pick the
rule that wins here, and propose a test with real users. Default: offer undo
rather than an "Are you sure?" dialog, unless the action is permanent or a
mistake is expensive. Example: a to-do list that confirms every checkbox tick
should drop the prompt and show a brief undo toast, because ticks happen
constantly and are trivial to revert.

## Planning usability work

When the user asks how to test or plan, use `references/method.md`.

## Out of scope

- Pure visual styling (colour, spacing, type scale): explain that this skill
  is about usability, and use `ui-taste` or `book-refactoring-ui`. Type
  choice: `book-web-typography`.
- Conversion-rate tuning: give the usability view, and say that conversion
  optimisation falls outside this skill.

## Further reading

When books are asked for, name title and author in plain text, with no link.
Examples: "Don't Make Me
Think" by Steve Krug; "Usability Engineering" by Jakob Nielsen; "The Design of
Everyday Things" by Don Norman; "Deceptive Patterns" by Harry Brignull.
