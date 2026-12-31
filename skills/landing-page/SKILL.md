---
name: landing-page
description: Use when building, rebuilding or reviewing a landing, marketing, product, launch, waitlist or event page, or its hero or banner, from a brief, PRD or existing site.
---

# Landing Page

Build a distinctive, conversion-aware landing page end to end: brief, message, structure, copy, hero art, responsive build, performance, accessibility, then a generate-then-review loop with screenshots. One page, one audience, one primary action.

## When to use

- A new landing, marketing, product, launch, waitlist, pricing or event page.
- A rebuild of an existing landing page. Keep the brand assets, real copy and working URLs unless the brief says otherwise.
- A hero section, a website banner, or a social or ad banner that belongs to the same campaign.
- A review of someone else's landing page. Run steps 1, 8 and 9 only: score the page and report the findings. Do not edit the page unless the task asks, and write a direction note only if the brief gives a direction (otherwise score rubric item 7 on the default tells alone).
- A banner only, with no page. Run steps 1, 2 and 4, then the banner workflow in `references/hero.md` section 5, then step 9.

Not for dashboards, app screens, multi-step forms or docs sites. If you are given one anyway, say so to whoever gave you the task, run steps 1, 2, 4, 6, 8 and 9 only, and name the skipped steps in the report.

Done when: the pass rule in `references/review-loop.md` section 3 holds (or 3 review rounds ran and the rest is reported), every line of the review checklist below is ticked or reported as a gap, and the step 9 report is delivered.

## Inputs

- The brief or PRD: product, audience, the one action you want, proof you are allowed to use.
- Brand assets: logo, colors, type, photography, existing site. Use only what is supplied or verified.
- The stack: the project's framework and CSS approach. With no project, ship one self-contained `index.html` with CSS custom properties and no build step.
- If facts are missing (price, real customer names, real numbers), use marked placeholders (rule "No invented proof") and list them. Ask only when a missing fact changes the page structure.
- Who you ask: whoever gave you the task. Ask once, with your recommendation, and continue with the rest while you wait. With nobody to ask, record the question at the top of your report and continue. In a horch fleet that is the orchestrator, the agent that assigned the task: `horch tell orchestrator "[<role>] QUESTION: ..."`, where `<role>` is the worker name you were given.
- Words used below: the owner is the person or team the page is for; the harness is the agent tool you run in; the report is your final output (step 9), delivered to whoever gave you the task.

For precedence between skills, see the Precedence paragraph in `ui-taste`. For platform API use, see the skill `web-platform-guides`: a guide id `<category>/<name>` is in `skills/web-platform-guides/references/<category>.md`.

## Workflow

1. **Write the brief read.** One line: "Page kind for audience; primary action; vibe; aesthetic family." Then list: the visitor's problem, the product's one differentiator, the top 3 objections, the proof you have. If a related `art-direction` or `ui-taste` skill is available, use it here to pick the aesthetic family. Then write the direction note of `references/review-loop.md` section 1: the review scores the page against it, and the 3-line hero direction of step 5 is its summary for the hero. Check: the read and the note are written down, and every later decision traces to them.
2. **Set the message hierarchy.** Fill the block in `references/copy.md` section 1: the value proposition, 3 supporting benefits, the proof for each objection, and the primary CTA label. Check: a stranger who reads only the hero headline and CTA can say what the product does and what clicking does.
3. **Choose the page pattern and section order.** Load `references/sections.md`. Pick 1 page pattern; map each section to a job (hook, proof, explain, handle objection, convert). Check: every section has exactly one job, and the "Layout variety" rule in `sections.md` section 4 holds for the planned order.
4. **Write the copy.** Load `references/copy.md`. Write every visible string before you style anything. Check: the copy self-audit in `copy.md` passes; every invented number, name or logo is cut or is a marked placeholder.
5. **Direct the hero and banners.** Load `references/hero.md`. Pick a hero paradigm and a real visual (supplied asset, generated image, real product UI, or a labeled placeholder slot with the exact aspect ratio). Check: the hero fits the first viewport at 390 px and 1440 px with the CTA visible.
6. **Build mobile first.** Use the project's stack. Set design tokens once (color, type scale, spacing, radius). Declare the below-768 px layout for every multi-column section. Load `references/performance-budget.md` before you add images, fonts, video or scripts. Check: the page renders with no console errors and no horizontal scroll at 320 px. For one self-contained `index.html`, also measure its weight now: `gzip -c index.html | wc -c` plus each asset it loads, against the first-load budget in `performance-budget.md`.
7. **Add motion last, if at all.** One orchestrated entrance or one scroll device beats many small effects. Native CSS is the first choice (guide `ui-behaviors/motion`); if the `motion-gsap` skill is available, use it for scroll work that CSS cannot do. Check: every animation has a one-sentence reason, uses only `transform` and `opacity` (exception: open and close to content size, guide `css/animate-to-intrinsic-sizes`), and stops under `prefers-reduced-motion: reduce`.
8. **Run the review loop.** Load `references/review-loop.md`. Screenshot at 390, 768 and 1440 px, score against the rubric, fix, and repeat until the pass rule in `review-loop.md` section 3 holds (at most 3 rounds, then report what remains). Check: the final screenshots and the scored rubric exist.
9. **Report.** Give the file paths, the screenshot paths, the rubric result, the measured budgets, the list of placeholders and facts that the owner must supply, each default you departed from with its reason, and any open question.

## Rules

- **One primary action.** One primary CTA intent per page. You may repeat it (hero, after proof, final section, sticky bar), but with the same label every time. Secondary actions look secondary.
- **The audience picks the aesthetic.** Do not pick a style at random or by habit. Regulated, public-sector and accessibility-first audiences override taste.
- **Hero discipline.** Headline at most 2 lines at 1440 px. Subtext at most 20 words. At most 4 text elements: optional eyebrow, headline, subtext, CTAs (1 primary and at most 1 secondary). Logo walls, ratings and feature lists go in the section under the hero.
- **No invented proof.** No fake testimonials, logos, counts, ratings, "limited seats" or countdowns. Every factual or numeric claim on the page ("2x faster", "used by 500 teams", "SOC 2 compliant") has a source: the brief, or a dated, verified source that your report names. A claim with no source is either cut, or shown and reported as an unverified goal ("Goal: setup in under 5 minutes"), never as a fact. Never invent a metric or a testimonial to fill a section. A placeholder is visible text on the page in square brackets (`[Customer quote, name, role]`) plus a line in your report. Write no code comment for it.
- **No fake product UI.** Do not draw a product screenshot with styled `<div>` boxes. Use a real screenshot, a real live component, a generated image, or a labeled placeholder.
- **One theme, one accent, one radius system.** The page does not flip light and dark between sections. The accent color is the same in every section. Corner radii follow one written rule.
- **Copy is content first.** No filler words (the list is in `references/copy.md` section 7), no em dash or en dash in visible copy, no cute wordplay you cannot explain.
- **Accessibility is part of done.** WCAG 2.2 AA: text contrast 4.5:1 (3:1 for 24 px+ or 18.66 px+ bold), visible focus, 24 x 24 px minimum pointer targets (44 x 44 px for primary mobile CTAs), one `h1`, no skipped heading levels, labels above inputs, alt text on meaningful images, keyboard access to every control, pause controls for anything that moves for more than 5 s.
- **Performance is part of done.** Meet the budgets in `references/performance-budget.md` or record why not.
- **Stay in your session.** You draft, screenshot, critique and revise in your own session. Do not start a subagent or a nested agent CLI. For an independent critique, ask whoever gave you the task for a separate reviewer (`review-loop.md` section 6).
- **What you decide.** The hard rules are honesty, accessibility, hero fit, one action, one theme and the budgets. Pattern, composition, section order, rhythm and the counts in the references are yours to decide: they are starting points. Depart from one when the brief or the direction note gives a reason, and name it in the report. The brief and its owner decide the audience, the action and the facts.

## Review checklist

- [ ] The brief read, direction note and message hierarchy are written down, and the page follows them.
- [ ] The hero headline plus CTA explains the product and the action.
- [ ] Every section has one job; the "Layout variety" rule in `sections.md` holds; no 3 image-text splits in a row.
- [ ] One CTA label per intent across nav, hero, body and footer; no CTA label wraps at 1440 px.
- [ ] Zero invented proof; every factual or numeric claim has a named source or is marked as an unverified goal; every placeholder is visible bracketed text on the page and listed in the report.
- [ ] Zero `—` and `–` characters in visible copy; zero banned filler words.
- [ ] Screenshots at 390, 768 and 1440 px show no overflow, clipping, overlap or orphaned CTA.
- [ ] Contrast, focus, target size, headings, alt text and keyboard checks pass.
- [ ] `prefers-reduced-motion: reduce` gives a static, complete page.
- [ ] LCP, CLS and weight budgets are measured and met, or the gap is reported.

## References

- `references/sections.md`: load at step 3 for page patterns, section patterns and layout rules.
- `references/copy.md`: load section 1 at step 2 for the message hierarchy block, and the rest at step 4 for headline and CTA formulas, section copy shapes and the copy self-audit.
- `references/hero.md`: load at step 5 for hero paradigms, hero visuals, banner sizes and banner art direction.
- `references/performance-budget.md`: load at step 6 for weight, Core Web Vitals, image, font and script budgets and how to measure them.
- `references/review-loop.md`: load section 1 at step 1 for the direction note, and the rest at step 8 for the screenshot procedure, the scored rubric and pass rule, the measurement snippets and the request for a separate reviewer.
