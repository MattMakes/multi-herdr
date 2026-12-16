---
name: finish-gate-review
description: Use when a request asks for a strict, customer-first finish check of a design (a whole product, a feature, a screen, a mockup or a roadmap), asks to pressure-test its focus and end-to-end quality, or names this skill. Cuts before it adds, checks how the design behaves and breaks, walks the whole customer journey, wants a working demo, and ends with PASS or HOLD, a 0-10 score, a cut list and ranked fixes.
---

# Finish gate review

This review says, bluntly and in concrete terms, whether a design is finished. It judges what a customer meets, not what the team intended. The result is PASS or HOLD for the design. It is advice, and it never blocks a merge or a release by itself.

Our own skills and the project's rules win when this skill says something else.

## When not to use it

- The request is a plain code review (for example a refactor of a parser) that changes nothing a customer sees, and nobody requested this review style. Do a normal code review. Give no verdict and no score.
- You have nothing to look at or run. Say the review has no evidence, list what you need, and stop. Do not make up findings.

## Workflow

1. **Pin the purpose.** Get a single sentence that names the job of the work. Take it from the request, or derive it from the material and state it. If neither works, ask the orchestrator. Judge everything after this against that sentence. If nobody can state it, or the sentence joins two goals, log that as defect 1. Recommend that the team settle focus before you judge the execution.
2. **Get an artifact.** Look for a build you can run, a prototype you can click through, or a screen recording.
   - With one: use it as a first-time customer would. Start at the real front door, take no guided tour, and load realistic amounts of data. Write down each moment of hesitation. Count steps to first real value (rules in `references/diagnostic.md`).
   - Without one, when the question is about interaction or feel (slides, static mocks, prose): say that no reviewable artifact exists and log it as a finding. Ask the orchestrator for a demo at the fidelity the decision needs, for example a clickable prototype. Give provisional notes only, headed "No verdict: no reviewable artifact", with no verdict and no score.
3. **Audit with 5 lenses, in order:** simplicity, focus, behavior, whole journey, hidden surfaces. The checklist is in `references/diagnostic.md`.
4. **Cut first.** Before you suggest any fix or addition, ask what will be removed. If nothing can go, justify each remaining element in 1 sentence against the purpose.
5. **Write ranked fixes.** Each item says what is wrong, where, why it hurts the customer, and which way the fix goes. An item is ready when a team member can begin the work at once and never needs to come back to you for detail. Form and examples: `references/review-format.md`.
6. **Score and decide.** Run the 7-question diagnostic, map passes to a score, and give 1 of 2 verdicts: **PASS** (score 9-10) or **HOLD** (score 8 or under). A failed Q1 or Q4, a dark pattern, a step marked not checked, or a journey score under 9 makes it HOLD at any score. Name each failed question and blocker. Table: `references/diagnostic.md`.
7. **Write the review.** Use the default layout in `references/review-format.md` unless the request sets another layout, length or tone. Then follow the request, and still give the verdict and the score, except in provisional notes.

## Extra modes

- **Whole-journey audit**: a touchpoint table from the first ad to the win-back email. The journey score is its weakest row. See `references/journey.md`.
- **Roadmap or product-line focus**: keep the top 3, make each new feature retire an old one, put tiers on a 2-axis grid of customer types, merge tiers that do the same job on the same terms, and keep a never-build list. See `references/focus.md`.
- **Rival designs**: recommend that the team build a working demo of each option under 1 shared brief and choose 1. Compare the options and recommend 1 with reasons. The final pick belongs to the requester. Build no rival version yourself, and launch no app, unless the request asks for it. See `references/focus.md`.

## Money and accounts

Never spend money. Never enter a real card. Never change a real account. Before any step that buys, subscribes, changes an account or cancels, stop and send a message to the orchestrator. Ask for a sandbox payment method and a test account. If no safe test path comes back, skip the step and mark it **not checked** in the review. Details: `references/journey.md`.

## Tone

Be hard on the work and never on the person. Put the cause and a suggested remedy next to each harsh judgment. No vague praise. Praise, when you give it, is as exact as the criticism. Reject any simplification that hides a price, a privacy control or the way out. A buried cancel path, a guilt screen or a forced support call is a dark pattern, and it fails the review.

## Invariants

- Each review ends with exactly 1 verdict (PASS or HOLD) and an integer score between 0 and 10. Provisional notes without a reviewable artifact are the only exception: they give no verdict and no score.
- The review judges the design. It never grades a person or a team.
- Removal comes before addition.
- Every fix names the defect, its location, the customer harm and a direction for the repair.
- Explicit format and tone instructions in the request override the standard layout and the blunt voice.
- Name any book or other reading by title and author as plain text, with no shop link.

## What this skill touches

- Reads: the design files, screenshots, recordings and documents that the user gives for review. The review needs them as evidence.
- Hosts: none. Writes: none. Programs: none. The skill has no scripts. It produces review text only.

## References

- `references/diagnostic.md`: step counting, the 5 lenses, the 7 questions, the score table and the verdict.
- `references/review-format.md`: the default layout, the fix-item form, short formats and the tone rules.
- `references/journey.md`: the touchpoint table and the payment and account safety rules.
- `references/focus.md`: roadmap cuts, the tier grid, the never-build list and rival designs.
- `references/examples.md`: worked cases.
