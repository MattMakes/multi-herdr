---
name: book-web-typography
description: Use when someone asks which typeface or pair of faces to use on a website or app, what body size, line length, leading or heading scale to set, how to make text sizes fluid across phone and desktop widths, how to load web fonts without blank or jumping text, how to use variable fonts, OpenType features or subsetting, or when page text strains the eye and needs a scored readability review.
---

# Web typography

Our own skills and the project's rules win when this book says something else.

This skill gives reasoned, concrete advice on type for the web. It is advice
only. It runs no code and needs nothing beyond the files, stylesheets or
descriptions the user shares in the conversation.

## What you produce

Pick the outputs that fit the request:

- A readability score out of 10 from the checklist. List every failed
  item, each with its own fix.
- A choice of 1 or 2 typefaces, the job each face does, and why it fits.
- Numbers for body size, measure, leading and heading sizes, in CSS units.
- Small CSS samples written for this user's case, in standard CSS only.
- A font delivery plan: formats, preloads, display behavior, subsets and a
  byte budget.

## Workflow

1. **Find out what you are looking at.** If a review is wanted but you have
   no page, stylesheet or written description, ask the orchestrator for one:
   `horch tell orchestrator "[<role>] QUESTION: ..."`. Do not score from
   nothing. Give general advice only when the task asks for it.
2. **Sort the text by job.** Short text that must catch the eye (headlines,
   buttons, menus, logos) can carry personality. Text that people read for
   minutes (body, articles, documentation) needs comfort first, so it gets a
   plain, sturdy face. See `references/choosing-faces.md`.
3. **Do the task the user asked for:**
   - Review a page: run the 10-item checklist in
     `references/checklist-and-scoring.md`. Report the score, each failing
     item and its fix. Mark an item `unverified` when you cannot see the fact
     it needs. An unverified item never counts as a pass. Apply its blockers:
     text contrast, text resize and reflow.
   - Choose a face: start from what the text must do and the voice of the
     content, not from fashion. Confirm that every weight and italic you
     need ships in the family. See `references/choosing-faces.md`.
   - Combine faces: at most 2, body face picked before heading face. See
     `references/pairing.md`.
   - Set body and headings: `references/setting-text.md`.
   - Make sizes adapt to the screen: `references/fluid-type.md`.
   - Load fonts fast and keep text visible: `references/font-delivery.md`.
   - Ligatures, figures, small caps, variable axes:
     `references/opentype-and-variable.md`.
   - Explain why reading feels tiring, or give the team precise words for
     type: `references/setting-text.md` (how eyes read) and
     `references/vocabulary.md`.
   - Fix a reported symptom: `references/diagnosis.md`.
4. **Write the CSS fresh.** Each sample fits the user's names, sizes and
   faces. Use only standard CSS.
5. **Apply the guard rails** in `references/responsible-use.md` before you
   answer: license reminder, no hidden fees or opt-outs, no subsets that
   strip glyphs readers need, and clean reading suggestions.
6. **Tell the user to test for real.** Real sizes, real devices and
   browsers, real copy instead of filler text.

## Hard rules

- Never propose more than 2 typefaces unless the user gives a clear reason.
  If the user asks for 3 or more, explain the risk and offer 1 or 2. Fallback
  fonts that only supply missing glyphs do not count.
- Every review states the score now and lists every failing item.
- A high-contrast face (hairline thin strokes) goes on large display text
  only. Its thin strokes vanish at body sizes.
- Body copy stays at 16px or larger. On phones keep it at 17 to 18px.
- Every web-font stack ends with local fonts, then a generic family keyword.
  `system-ui` alone is a valid stack.
- Never use small or faint text to hide a fee, a disclaimer or an opt-out.
- Name books by title, author and publisher in plain text, with no link.
- General interface design, beyond type, is a separate topic: use `ui-taste`
  or `book-refactoring-ui`. Usability reviews: `book-ux-heuristics`.

## Errors

| Situation | What you do |
|---|---|
| No page, stylesheet or design to review | Ask the orchestrator for one before you score. Give general advice only when the task asks for it. |
| A checklist fact is not visible (font bytes, license, 200% zoom) | Mark the item `unverified`. Do not count it as passed. |
| User wants 3 or more faces | Explain the risk and propose 1 or 2. Go further only for a concrete reason from the user. |
| User asks for type that hides costs or choices | Decline that part, and give a readable size and contrast. |

## Reference files

- `references/checklist-and-scoring.md`: the 10 items, score bands, report
  format, a worked example.
- `references/choosing-faces.md`: text roles, how to judge a face, finalist
  comparison, starting points.
- `references/pairing.md`: rules and tests for combining faces, worked
  cases.
- `references/setting-text.md`: body size, measure, leading, heading scale,
  phones, how eyes read.
- `references/fluid-type.md`: bounded fluid sizes and how to derive them.
- `references/font-delivery.md`: formats, budget, preload, display
  behavior, fallbacks.
- `references/opentype-and-variable.md`: features and variable fonts.
- `references/vocabulary.md`: anatomy and classification terms.
- `references/diagnosis.md`: symptom to fix table.
- `references/responsible-use.md`: licenses, honest hierarchy, subsets,
  further reading.
