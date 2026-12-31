# States, interaction, and motion

Generated UI styles one state, the happy default. Interfaces break in the other seven.

Read the `web-platform-guides` guide that a line names before you write that part. This file states the behavior and its reason; the guide holds the current API name, its browser support and its fallback, so check those against the browsers the project targets. Without that skill, see Precedence in `SKILL.md`.

## The eight states

| State | When | Treatment |
| --- | --- | --- |
| Default | at rest | base style |
| Hover | pointer over, inside `@media (hover: hover)` | one signal: a color shift, a 1 px lift, or an underline; not several |
| Focus-visible | keyboard focus | `outline: 2px solid var(--color-focus); outline-offset: 2px;` appears instantly |
| Active | while pressed | `translateY(1px)` or `scale(0.98)`, darker fill |
| Disabled | not available | `opacity: 0.55`, `cursor: not-allowed`, native `disabled`, or `aria-disabled="true"` with a script that blocks the action (`accessibility/accessibility`), and a reason nearby |
| Loading | working | label stays readable or is replaced by an inline spinner (a labelled `<progress>` without `value`, `ui-components/spinner`); skeletons for known layouts |
| Error | failed | message, icon or border change on `:user-invalid`, with `aria-invalid` equal to it (`forms/required-feedback`); never color alone |
| Success | done | quiet: a check or a label change; no celebration for visible results |

A production interactive element is not finished until it has all of the states that apply to it. For a component build, render every state on one demo page (force hover and focus with classes such as `.is-hover` next to the real pseudo-classes) and check each one.

## Focus and targets

- Never `outline: none` without a replacement. Use `:focus-visible`, not `:focus`.
- The ring is 2 to 3 px, 3:1 or more against its surroundings, and never animated.
- Touch targets 44 x 44 px or more. Extend small icons with padding or an `::before` inset.

## Forms

- Label above the input, visible, never a placeholder used as a label. Placeholders show format (`01 Jan 2026`), not instructions.
- Help text between the label and the input, always visible, so autofill does not cover it. The error goes below the input and does not replace the help (`forms/validate-after-interaction`). The error slot reserves one line (`min-height: 1lh`) so an error does not push the page.
- Show errors with `:user-invalid`, not `:invalid` and not a touched class. Check an edited field on blur; while the user types, only clear an error (`forms/form-basics`).
- Error text: what happened, why if known, what to do. Name it in `aria-describedby` only while it shows, and announce it from one polite live region (`accessibility/accessible-error-announcement`).
- One height for inputs and the buttons beside them (48 px floor on touch), with text of 1rem or more.
- `border-width` is the same in every state. Reserve the focus ring with `outline: 2px solid transparent` at rest so focus causes no layout shift.
- Never disable submit to block errors. Disable it only while a valid submit is in flight (`forms/form-basics`).
- Native `<select>`, checkbox, radio, and switch. Brand them with CSS and do not rebuild them: a select with `forms/select-branded`, checkbox, radio, and range with `forms/accent-color`, an on/off control with `forms/switch`.
- Specific `autocomplete` on personal fields, and an autofilled field stays readable in the palette (`forms/autofill-highlight`).

## Overlays

- Modal: the native modal `<dialog>`, so the browser makes the page behind inert, traps focus, and closes on Escape; add no `inert`, no manual focus trap, and no Escape handler. Always a close button. Decide what else closes it: a backdrop click can, but a form with unsaved changes is guarded against an accidental close. First focus goes to the first field, or to the safe action of a destructive confirmation. The attributes for all of this are in `ui-components/dialog`. Keep it centered: `position: fixed; inset: 0; margin: auto; height: fit-content; max-height: min(80dvh, 40rem);`. Stop page scroll with `overscroll-behavior: contain` on the dialog and its backdrop, never with a lock on `html` or `body` (`ui-behaviors/prevent-page-scroll-under-modal-dialog`).
- Menus, popovers, panels: the native popover with a declarative trigger. It is in the top layer, so no ancestor clips it and it needs no z-index. Anchor it to its trigger in CSS and let it flip at the edge of the viewport (`ui-atoms/anchored-panel`). Menu roles only with the full menu keyboard model (`ui-components/menu`).
- Tooltips: the native hint popover that opens on interest, at the default delay, and 0 s for the next one while one is open; hoverable, persistent, dismissible with Escape (`ui-behaviors/interest-triggered-tooltips`).
- Overlays enter and leave with CSS transitions, not script (`ui-behaviors/animate-to-from-top-layer`).
- Prefer undo to confirm: do reversible actions at once and offer Undo. A toast can repeat Undo, but the page also has it, because a toast goes away. Keep confirm dialogs for irreversible actions, and make the user type the name of what is destroyed.
- Toasts stack in one corner and do not move existing content. Use them for non-critical results and for effects the user cannot see. Failures go in an inline banner or a dialog. A toast stays until dismissed; if it must time out, pause it on hover and focus (`ui-components/toast`).

## Feedback timing

- Spinners: show after 150 ms; once shown, keep for at least 300 ms. No flash. In reduced motion they slow down and do not stop (`ui-components/spinner`).
- Copy-to-clipboard: the icon changes, and "Copied" shows beside the button for about 2 s in one element that is also the live region; no toast (`ui-components/copy-button`).
- Optimistic update: change the UI at once; on failure, roll back and show an error with Retry.
- Live values: announce the final value with `aria-live="polite"`, not every tick.

## Empty, loading, error screens

- Empty: one line that names what is empty, one line on why it matters, one action.
- Loading: a skeleton in the shape of the final layout for predictable content; a spinner with text for waits over 2 s; a progress indication for waits over 10 s.
- Error: say what failed and offer the next action. No `window.alert()`.

## Motion

Motion has a reason or it is cut. Valid reasons: feedback on an action, a change of state, guiding attention to the primary element, revealing a sequence that matters. "It looks nice" is not a reason. For scroll choreography, pinning, and timelines, use the `motion-gsap` skill if it is available.

- Animate `transform`, `opacity` and color, never a layout property. The one exception is open and close to the size of the content: an accordion is the native `<details>` with a CSS transition of its size; where the browser has no support it opens at once (`ui-components/accordion`, `css/animate-to-intrinsic-sizes`).
- Enter and exit of an element: a CSS transition from its starting style (`ui-behaviors/animate-element-entry-exit`). Change of view or layout: a view transition (`ui-behaviors/same-document-transitions`, `ui-behaviors/cross-document-transitions`).
- Name the transitioned properties. Never `transition: all`.
- Easing tokens; never the browser `ease`; the `linear` keyword only for progress, loaders, and scroll timelines. The values below are starting points: keep the project's tokens when it has them, and tune the durations to the tone in the design read.

```css
:root {
  --ease-out: cubic-bezier(0.16, 1, 0.3, 1);    /* entering */
  --ease-in: cubic-bezier(0.7, 0, 0.84, 0);     /* leaving */
  --ease-in-out: cubic-bezier(0.65, 0, 0.35, 1);/* toggles */
  --dur-micro: 120ms;  /* press, toggle, color */
  --dur-short: 220ms;  /* hover, tooltip, menu */
  --dur-long: 420ms;   /* modal, drawer, page reveal */
}
```

- Exits take about 75% of the entrance duration.
- No overshoot or bounce on UI state. Springs only for physical interactions (drag release, swipe), as a CSS easing on a transform (`ui-behaviors/physics-based-easing`).
- One orchestrated entrance per page, staggered in CSS by the position of each sibling (`ui-behaviors/dynamic-sibling-animations`), total under about 500 ms. No fade-up on every section.
- At most three motion primitives per page (for example: one entrance, one hover lift, one marquee). At most one marquee.
- No scroll event listeners for effects. First choice: CSS scroll-driven animation (`ui-behaviors/scroll-entry-exit-effects`). Then IntersectionObserver, then the motion library's scroll API. Heavy work after a scroll waits until the scroll ends (`performance/defer-work-until-scroll-ends`). No parallax by default.
- No infinite loops except functional loaders. No cursor followers, no custom cursors.
- Carousels are native scrollers with snap and real buttons, and advance manually (`ui-components/carousel`). Motion that starts by itself and lasts over 5 s has a visible pause control; a pause on hover is not enough (WCAG 2.2.2, `ui-behaviors/motion`).
- Nothing flashes more than 3 times per second.
- `will-change` only on the element, only while it animates.
- In React, continuous values (pointer, scroll) use motion values or refs, never component state.

Reduced motion is a first-class state. Decide it for each animation: movement in a no-preference query, or a gentler form in a reduce query. No global duration override, because it makes some motion more abrupt and stops loaders (`ui-behaviors/motion`):

```css
.card { transition: opacity var(--dur-short) var(--ease-out); }
@media (prefers-reduced-motion: no-preference) {
  .card { transition: opacity var(--dur-short) var(--ease-out), translate var(--dur-short) var(--ease-out); }
}
```

Spatial motion becomes an opacity crossfade of 150 ms or less. Functional motion (progress, spinners) still runs.

Before handoff, ask of each animation: if it were instant, would the user lose information? If not, remove it.
