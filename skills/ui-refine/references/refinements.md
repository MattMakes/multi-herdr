# Scoped improvements

These sub-commands change one named target. Shared rules for all of them:

1. Touch only the target the user named. Everything around it stays as it is.
2. Work in the vocabulary of the current system: its tokens, fonts, radii, shadows and components. A new color, font, radius, shadow or primitive needs the user's approval after a question.
3. Keep the content and every working behavior. Wording changes only in `clarify`, or when the user asks.
4. Meet the floor in `references/quality-floor.md`.
5. Finish as `SKILL.md` section 6 says. Its last point is the hand-off: recommend `polish` on the same target in your reply, and do not run it.

Example: on a page with a 3-color palette and 2 fonts, `bolder` on the testimonials band changes only that band. It adds no fourth color and no third font unless the user says yes to a question. The quotes keep their exact words.

## Intensity

- **`bolder`:** bring one weak section up to match the force of the sections around it. Use scale, weight, contrast and space from the system. Do not reach for effects.
- **`quieter`:** lower the intensity (saturation, weight, motion, density) and keep the craft. Calm is not the same as bland.
- **`distill`:** remove what does not serve the job: extra controls, repeated messages, decoration with no role. Merge steps when it is safe to do so.

## Visual craft

- **`colorize`:** add color with a purpose: state, grouping, emphasis, brand moments. Use the color strategy in `references/build.md`. Check contrast after each change.
- **`typeset`:** fix the type hierarchy. Use a clear scale, fewer sizes, real weights, a good measure and tuned line height. Use tabular figures in data. If the face is the system default on a web project, propose one alternative and ask before you change it (rule 2). On native platforms keep the system text styles.
- **`layout`:** fix space and rhythm. Use a spacing scale, consistent gutters, alignment to a grid, and grouping by proximity. Hierarchy comes from position and space before it comes from size.

## Motion and character

- **`animate`:** add motion that explains: entry, change of state, cause and effect. Use one main moment per view, with an exponential ease-out and short durations. Animate `transform` and `opacity`. Honour reduced-motion settings.
- **`delight`:** add personality in small, earned places: a success moment, an empty state, a well-written line. It must never slow a task.
- **`overdrive`:** demanding effects: shaders, physics-driven motion, scroll-linked scenes. Use only on Persuade or Experience surfaces, or when the user asks. Provide a fallback for weak devices and for reduced motion, and keep the page fast.

## Robustness and clarity

- **`harden`:** add error states, handle overflow (long names, long words, huge numbers), and make the layout survive translation: longer strings, right-to-left, other date and number formats. Cover offline, slow and partial-failure states.
- **`clarify`:** rewrite labels, microcopy and error text. Name actions. Explain recovery. Ask before you change a factual statement.
- **`onboard`:** design the first run and the empty states. Show the value early, ask for little, and lead to the first useful action.
- **`adapt`:** make the target work across devices: phone, tablet, desktop, touch and pointer, portrait and landscape. On native platforms, follow `references/native.md`.
- **`optimize`:** find and fix interface performance problems: image weight and format, font loading, layout shift, long tasks, needless re-renders and large bundles. Measure before and after. Use the project's own commands to measure, if it has them.

## Consolidation

- **`extract`:** find patterns that repeat (the same values, the same component built several times) and turn them into shared tokens and components. Change no look on the way. Offer to update `DESIGN.md`, and write it only on a yes.
