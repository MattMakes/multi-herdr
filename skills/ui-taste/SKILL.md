---
name: ui-taste
description: Use when building, styling, or reviewing any web interface - a page, a component, or a screen - and the result must not look generic or AI-generated, or when a UI needs a scored design critique.
---

# UI Taste

Goal: an interface that reads as designed for its brief, not generated, proven by checks and not by impression. This skill serves two modes:

- **Build**: follow the rules while you write markup and styles.
- **Review**: score an existing interface against the rubric, and do not edit it.

Most generated UI fails in the same places: default fonts, one blue or purple accent everywhere, centered everything, three equal cards, invented numbers, missing states.

Done when (build): the six widths are rendered, every hard gate is `pass`, `pass with reason` or `n/a`, no axis is below 3, and the report is output. With no browser, a gate that needs a render is `not checked` with the reason; when every other gate meets this line, hand the work off as `Needs work (unverified)`, never as `Ship`. Done when (review): the report is output and no file is edited.

## When to use

- You build or restyle a page, a section, a component, or an app screen.
- You review a UI (code, screenshots, or a live URL) and must give a score and a ranked fix list.
- Not for: brand strategy, a full design system, motion choreography, or image generation. For those, use `art-direction`, `brand-identity`, `design-system`, `motion-gsap`, or `design-imagery` if they are available. For changing an existing site step by step, use `ui-redesign` if available.

## Inputs

- The brief: audience, the one job of the interface, the tone, the brand assets.
- The direction contract, if the project has one: the file that records the agreed look, `DESIGN-DIRECTION.md` in the project root or the path the brief names (the `art-direction` skill writes it).
- The project: framework, styling method, existing tokens (CSS custom properties, Tailwind theme, `tokens.json`, `design.md` or `DESIGN.md`), installed fonts, icon library, motion library.
- For review: the files, screenshots at the widths in the rubric, or a URL.

Order of authority on look, highest first: the brief and the brand, the direction contract, the design-system file (`design.md`, `DESIGN.md`, a token file), then the defaults of this skill, which fill only what the others leave open. The floors (see Rules) hold under all of them. When two sources disagree, follow the higher one and name the conflict in the report.

## Workflow

1. **Scan the project before you choose anything.** Record the font stack, palette tokens, spacing scale, icon set, motion library, and framework, each with a `file:line`, and the direction contract if there is one.
   Done when: you can list what you will preserve and what you will introduce.
2. **Write the design read.** One line: `Reading this as: <page kind> for <audience>, tone <one precise word>, structure <named layout>, density <airy|medium|dense>, because <fact from the brief>.` Take the tone from the audience, the subject, and what the user must feel or do. Any precise word is allowed; the tone tables in the references are examples. "Clean and modern" is not a tone. A named layout is, for example, a split, an index, a masthead, or a side rail. Two examples:
   - `Reading this as: booking page for parents of first-time swimmers, tone reassuring, structure split, density airy, because the brief says parents call first to ask about safety.`
   - `Reading this as: incident console for on-call engineers, tone austere, structure side rail, density dense, because they open it at night to find one failing service.`

   If two readings are equally likely and the choice changes the build, ask once (see "When you must ask"). Otherwise state your inference and continue.
   Done when: the read is in your output or report.
3. **Lock the tokens.** Define color, type, spacing, radius, easing, and duration tokens in one place before any component code (`references/color.md`, `references/typography.md`, `references/layout-and-space.md`). Reuse existing project token names.
   Done when: every color and `font-family` in the work refers to a token.
4. **Build structure, then surface, then states.** Choose the layout first, then type and color, then all states of every interactive element (`references/states-and-interaction.md`). Write the copy with `references/copy.md`.
   Done when: every interactive element has default, hover, focus-visible, active, and disabled styles, plus loading, error, and success where they apply.
5. **Render.** Use a browser tool and take a screenshot at 320, 375, 414, 768, 1280 x 800, and 1440 px wide. If a width shows a fault, fix it and render that width again. If no browser tool is available, or it fails twice, continue without renders and mark each gate that needs one `not checked`.
   Done when: you have a screenshot for each width, or the reason why not.
6. **Self-critique and fix.** Run the hard gates and the six-axis score in `references/rubric.md` on those renders and the code, and the searches in `references/anti-patterns.md`. Fix every failed gate and every axis below 3, render the changed parts again, and repeat once. If it still fails, the brief or the structure is wrong: change the structure and run the critique a third time. If a gate or an axis still fails after that, stop and report the failures and what you tried to whoever gave you the task.
   Done when: every gate you could check is `pass`, `pass with reason` or `n/a` and no axis is below 3, or you stopped after the third round and reported.
7. **Report.** This is the handoff that the references name. Give the verdict, the design read, each hard gate with its result and evidence, the six-axis score, the widths rendered, the anti-pattern hits fixed or justified, the reason for each default you broke, and each check you did not run.
   Done when: the report covers every item of the Review checklist below.

**Review mode** uses steps 1, 2, 5, and 6, then outputs the report format in `references/rubric.md`. Do not edit files: in step 2 infer the design read from the interface and mark it `inferred`; in steps 5 and 6 list the faults and the fixes, and do not make them. A review of screenshots only has no code and no browser: in step 1, record the fonts, colors and spacing you can see, marked `from screenshot`; in step 5, use only the widths the screenshots show. List each width and each gate that needs code or a render as `not checked`.

**Scope.** For a single component or an app screen, a gate with no subject (the hero gate L4, the section gate L5, the nav rules) is `n/a` with the reason. The same holds for the anti-pattern searches.

## When you must ask

Ask whoever gave you the task, through the channel the task gives you. In a horch fleet that is `horch tell orchestrator "[<your teammate name>] QUESTION: ..."`. Ask once, with both readings and your recommendation. Do not wait: continue with the parts that the answer does not change. With nobody to ask, no channel, or no answer when the rest is done, continue on your recommendation and record the question and the assumption in the report.

## Rules

A summary. The gate (`references/rubric.md`) or the file in brackets holds the numbers and the check, and decides. Read the gate tables before step 3: they are the target.

**Floors.** Never broken, whatever the brief says.

- **Complete output.** Deliver every file, section, and state that was asked for. No stubs, "similarly for the others", or skeletons in place of an implementation. If the work is too large, stop at a clean boundary and state what remains (S6).
- **Honest content.** Do not invent metrics, customer names, logos, testimonials, or awards. Use a labeled slot (`metric to confirm`) or remove the section (S4).
- **Legible and operable.** Text is large enough and has enough contrast. Keyboard focus is always visible. Touch targets fit a finger. Nothing relies on color alone. All motion has a reduced form, and nothing flashes more than 3 times per second (A1 to A8, T3). Every control and every data view has its states (S1, S2).
- **Fits the screen.** No horizontal scroll and no wrapped button or nav label at the six widths (L2, L3).
- **Respect the project.** Do not replace an existing design system, framework, or global stylesheet. Add to the global stylesheet; never remove its framework directives. Check `package.json` (or the equivalent) before you import a library.

**Defaults.** Taste, held firmly, because each one is a place where generated UI goes wrong. You decide how to apply them to the brief; whoever gave you the task decides the brief and the brand. A break needs one line of reason, from the brief or another source above this skill (see Inputs), written in the report; its gate is then `pass with reason`. A rule in a reference file with no gate is a default too, unless it restates a floor. A value called a starting point is yours to change with no reason written.

- **Tokens only.** No raw color or `font-family` outside the token block. A new value becomes a named token first (C5).
- **Type.** A pairing chosen for the tone, not by habit, on one fixed scale, with a readable line length and roman headings (T1, T2, T4 to T8).
- **Color.** One accent, kept for emphasis. Neutrals are tinted toward the accent hue, with no pure black or white base. No gradient text (C1 to C7).
- **Layout.** Every gap, padding, and margin is on one spacing scale (L1). No row of three equal icon cards, no card inside a card, no centered-everything hero, and the section layouts vary (L4 to L7).
- **Motion.** Every animation has a reason, and never moves a layout property (`references/states-and-interaction.md`, Motion).
- **Imagery.** No faked browser bars, phone frames, or dashboards as product previews. Use a real screenshot, a labeled placeholder slot, or no image. One icon library; no emoji as icons (`references/imagery.md`).

## Precedence

Modern platform guidance wins on platform API use and browser support. On look, the order under Inputs decides, and `ui-taste` comes before other look skills. For a scroll effect, native CSS comes before a motion library.

The platform guides are the skill `web-platform-guides`. A guide id `<category>/<name>` in the references of this skill, for example `ui-components/dialog`, is a guide in `skills/web-platform-guides/references/<category>.md`. A path that starts with `skills/` starts at the folder that holds the skill folders. Before you write a dialog, menu, tooltip, form, scroll effect or layout helper, find its guide in `skills/web-platform-guides/references/index.md` and read it: the guide holds the current API name, its browser support and its fallback. If that skill is not present, use the current platform documentation, check support against the browsers the project targets, and say so in the report.

## Review checklist

- [ ] Design read stated; tokens defined in one place and used everywhere.
- [ ] Every hard gate has a result and its evidence, and every axis a score; none fails or is below 3 (in review mode: each one that does has a fix).
- [ ] Anti-pattern searches run; every hit fixed, or justified in one line of the report.
- [ ] Rendered at all six widths, or each width not checked is named with the reason.
- [ ] All copy re-read: no invented facts, no banned phrases, no broken or "clever" lines.
- [ ] Every requested deliverable is present and complete.

## References

- `references/rubric.md` - load before step 3, for step 6 and for every review: hard gates, scoring, report format.
- `references/anti-patterns.md` - load for step 6 and reviews: named generic patterns, each with a fix.
- `references/typography.md` - load when you choose fonts or a type scale.
- `references/color.md` - load when you build or check a palette, contrast, or dark mode.
- `references/layout-and-space.md` - load when you plan structure, spacing, hero, sections, or responsive behavior.
- `references/states-and-interaction.md` - load when the UI has buttons, forms, overlays, or motion.
- `references/copy.md` - load when you write or review visible text.
- `references/imagery.md` - load when the UI needs images, icons, logos, or product previews.
