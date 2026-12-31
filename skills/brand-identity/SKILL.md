---
name: brand-identity
description: Use when defining or auditing a brand - positioning, messaging, voice and tone, logo system and usage rules, color and type roles, imagery style - or when writing brand guidelines that designers, writers, and agents must follow.
---

# Brand Identity

Turn a product into a brand that people recognize and trust: one idea, said in one voice, shown with one consistent visual system, and written down so that others apply it without guessing.

Goal of one job: the brand guidelines document (or the one part, or the audit findings) that the brief asks for, written so that a person who never met the team can apply it, plus a report of what is still open. "The brief" is the task text you were given.

## When to use

- A new product, company, or feature needs a name-level identity: positioning, voice, logo direction, colors, type.
- Brand material exists but is scattered or inconsistent and needs one guidelines document.
- Copy or design must be checked against the brand (a consistency audit).
- A design system needs brand inputs (colors, fonts, tone for UI text).

Not for: generating images, logo renders, or brand boards (use the `design-imagery` skill if available); building tokens and components in code (use `design-system` if available); page-level visual direction (use `art-direction` if available). When one of these skills is not available to you (in a horch fleet, `horch skills list` shows the ones you have), do not do its work here: list that part as open work in the report, so that whoever gave you the task can route it.

## Inputs

- The product: what it does, for whom, the problem, the category, the price position.
- Audience segments and the context where they meet the brand.
- Competitors or alternatives (3 to 5).
- Existing assets: name, logo files, colors, fonts, copy, past guidelines, legal constraints (trademarks, regulated claims).
- The output the requester needs: a full guidelines document, one part (voice only, logo rules only), or an audit.

Questions: who gave you the task is who you ask (in a horch fleet that is the orchestrator: `horch tell orchestrator "[<your teammate name>] QUESTION: ..."`). Ask only when the audience, the category, the required output or a missing prerequisite changes the result. Ask once, with the evidence, the affected step and your recommendation; state your assumption and continue on the steps that do not depend on the answer. With nobody to ask, record the question in your result and continue. Do not wait on a human prompt or add approval checkpoints to work that is already authorized.

Who decides: you choose the brand idea, the voice traits, the logo direction, the palette and the type, each with its reason. The requester owns the facts about the company, the assets it wants kept, legal clearance and final sign-off. Never invent facts about the company (customers, numbers, awards); mark them as placeholders.

## Workflow

Pick the steps by the output the brief asks for:

| Job | Steps |
|---|---|
| Full guidelines document | 1 to 7, then 9 |
| One part (voice only, logo rules only) | 1, 3, the step of that part (4 or 5), 6 for that section only, then 9. If the strategy or the brand idea does not exist, write a one-paragraph assumed version, mark it as an assumption, and go on |
| Audit only | 1, 8, 9. If no guidelines exist, audit against the most common usage in the assets themselves and report "no guidelines" as the first finding |

When a check fails: revise the choice and run the check again. After 2 failed revisions of the same check, stop revising: keep the best version and report the check, what you tried and your recommendation as open work in step 9.

1. **Audit what exists.** Collect every current brand asset and every place the brand appears (site, app, docs, social, email). Note conflicts: two logos, five blues, three tones.
   Check: an inventory table (asset, location, status: keep, fix, retire). For a new brand with no assets, the table is one line: "none - new brand".

2. **Write the strategy.** Fill the positioning statement, value proposition, mission, and 3 to 5 supporting messages with proof points. Load `references/voice.md` (messaging section).
   Check: the positioning passes the 5 message tests of `references/voice.md` (clear, different, credible, relevant, consistent).

3. **Find the brand idea.** The idea is one core metaphor that connects what the product does to how the brand looks and sounds (for example "a well-kept ledger", "a lighthouse", "a workbench"). Write 3 candidates from different angles (function, feeling, audience), pick one, and say in one line why each of the others lost. Load `references/visual-identity.md` (brand idea section).
   Check: one sentence that a competitor could not use. Every later choice (symbol, color, type, voice trait) can point back to it.

4. **Define voice and tone.** Choose 3 to 5 traits written as "X, not Y". Place the brand on the 4 voice spectrums. Write tone shifts per context, a vocabulary list (use, avoid), and rewrite 3 real strings from the product. Load `references/voice.md`.
   Check: the 3 rewrites follow the traits; a reader can tell them apart from a competitor's copy; every banned term has a reason.

5. **Define the visual identity.** Logo system (type, concept, variants, clear space, minimum sizes, color versions, misuse), color roles, type roles, imagery, iconography. Load `references/visual-identity.md`. The logo deliverable is a written direction; draw a mark (a simple SVG concept) only when the brief asks for one.
   Check: the logo concept is one sentence that traces to the brand idea, and every logo rule has a value; when a mark exists or was drawn, it also passes the mark checks of `references/visual-identity.md` (16 px, one color). Each text color has a computed contrast ratio on each background it is allowed on (4.5:1 for text, 3:1 for large text and UI), never an estimate by eye. The palette has 1 primary, at most 1 accent, neutrals, and status colors, or the guidelines give the reason for another count.

6. **Write the guidelines.** Fill `references/guidelines-template.md`. Save to the path the brief names, otherwise where the project keeps its docs, otherwise `docs/brand-guidelines.md`.
   Check: the quick reference fits on one screen; every rule has a do and a don't or a value; placeholders are marked `TODO(owner)`.

7. **Map to tokens (a table only, no code).** The goal: every brand value has exactly one named home in code. Map brand colors and fonts to the design token names the project already has; when it has none, propose names and list "create tokens" as open work for `design-system`. Map UI voice to microcopy rules (errors, empty states, buttons). Then add the table to section 9 of the guidelines.
   Check: a mapping table brand name to token name to value. If the project has a `DESIGN.md` (the project's design-system summary, when one exists), it and the guidelines agree.

8. **Audit (only when the brief asks for a review or for approval of an asset).** Skip this step when the brief asks for neither. Check each surface against the guidelines with the consistency checklist in `references/guidelines-template.md`. For an asset that is about to ship, also run the approval readiness checklist of the same file (purpose, accessibility, technical, legal).
   Check: a findings table (surface, rule, issue, fix, severity), most severe first, and an approval line for each asset that ships.

9. **Report.** Run the review checklist below. Then send the guidelines path or the findings table, the `TODO(owner)` placeholders, the assumptions, and the open work to whoever gave you the task; with nobody to send to, they are the top of your final answer.
   Check: the report names each of the 4 items, or says "none".

## Rules

- Strategy before visuals. Do not choose a color, a font, or a symbol before the brand idea of step 3 exists (for a one-part job: its assumed version).
- One brand idea. Every symbol, color, and voice trait serves it; drop what does not.
- Specific beats grand. Taglines are short and concrete; generic claims are banned (the list and its one exception: `references/voice.md`, Vocabulary).
- Voice stays constant; tone changes with context (support is calmer than launch copy).
- Logo, color, type, imagery and icon rules: `references/visual-identity.md`. Its counts and sizes (1 primary, at most 1 accent, 2 type families) are defaults; depart from one only with a reason tied to the brand idea, written in the guidelines. Three rules have no exception: compute contrast, never rely on color alone, and never misuse the logo (the Misuse list there).
- Use official assets only; never redraw or approximate a partner's or a third party's logo.
- Write every rule so a person who never met the team can apply it.

## Review checklist

Run it at step 9. The job is done when every line that belongs to your job holds, or is named in the report as open work.

- [ ] Positioning passes the 5 tests and names the audience and the alternative.
- [ ] One brand idea sentence exists and later choices reference it.
- [ ] Voice: 3 to 5 "X, not Y" traits, tone per context, vocabulary, 3 rewrites.
- [ ] Logo: concept reason, variants, clear space, minimum sizes, color versions, misuse list; mark checks run if a mark exists.
- [ ] Colors have roles, values in hex (and RGB for print if needed), and computed contrast.
- [ ] Type roles, sizes, weights, and line heights are defined.
- [ ] Imagery and icon direction are stated with do and don't.
- [ ] Guidelines saved; placeholders marked; token mapping done.

## References

- `references/voice.md`: load at steps 2 and 4. Messaging framework, positioning templates, voice spectrums, voice chart, tone by context, vocabulary, rewrite method, tests.
- `references/visual-identity.md`: load at steps 3 and 5. Brand idea and symbol logic by category, logo types and concept methods, logo system rules, color and type roles, industry cues, identity modes, imagery and icon direction.
- `references/guidelines-template.md`: load at steps 6 and 8. Full brand guidelines document template, asset naming, the consistency checklist, and the approval readiness checklist that step 8 runs before an asset ships.
