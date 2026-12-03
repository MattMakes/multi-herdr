# Accessibility guides

Support data is as of 2026-11. "WCAG n" is a success criterion number.

## accessibility/accessibility

Use when: you build or review any interface for users of assistive technology, keyboard, zoom or voice.

Rules:

1. Treat standards as the minimum. Test with people and real assistive technology.
2. Put content in landmarks with 1 `<main>`, and name each `<nav>` when there are several. Name a `<section>` only with a reason, because it becomes a region (WCAG 1.3.1).
3. Use real headings in order with 1 `<h1>` (a modal can have its own), and none in `<summary>`.
4. Use lists for sets, ordered when order matters; not for paragraphs, checkboxes or radios.
5. Give tables a caption and header cells with `scope`. No layout tables; split complex ones.
6. Give 1 or 2 skip links before repeated blocks (WCAG 2.4.1). A heading target with `tabindex="-1"` helps magnifiers that ignore static targets, but skips content before it.
7. Use native elements before ARIA, with no redundant roles. `role="list"` restores list semantics that Safari drops outside `<nav>` with `list-style: none`, flex or grid. No interactive role on `<li>` unless the container role fits.
8. Give a role its full behavior and state (WCAG 4.1.2). `aria-disabled` keeps focus, so a script must block activation. Never hide or strip a focusable element or hide its ancestors.
9. Name natively first, with an explicit `for`/`id` pair for voice tools; prefer `aria-labelledby` when visible text exists. `title` names only an `<iframe>`. A placeholder is no label (WCAG 3.3.2). Do not name generic elements without a role.
10. Keep the visible text unchanged in the name (WCAG 2.5.3). Same target, same name; different action, different name. No role, state, help or error in the name.
11. Put help and errors in descriptions: `aria-describedby` for visible text, `aria-description` for other text. Do not repeat attributes or point at text whose link makes no sense alone. Set `aria-invalid="true"` only with an error message.
12. Set `lang` on page and parts (WCAG 3.1.1, 3.1.2). Give each page and iframe document a unique title, specific part first, and update it in single-page apps. Do not stop iframe scrolling.
13. Match focus order to reading order. `tabindex="0"` only for custom controls, `-1` for script focus, never positive or on static content.
14. Custom button: Enter on `keydown`, Space on `keyup`, and stop the Space scroll on `keydown`. No key handlers on native controls. A link with button role needs Space.
15. Keep the focus ring or replace it at 3:1 (WCAG 2.4.7, 1.4.11), with `:focus-visible`, `outline` and an offset. Add an outline in forced colours if you use `box-shadow`.
16. Make targets 24 by 24 CSS px (WCAG 2.5.8), larger on coarse pointers; smaller only if 24px circles on the centres meet no other target or circle.
17. Limit `touch-action` to `pan-y` for horizontal swipes or `pan-x`; keep `none` for drawing surfaces.
18. Give each `<img>` an `alt` of purpose, empty for decoration, without "image of". Informative inline SVG: `role="img"` and a `<title>` or `aria-label`; decorative: `aria-hidden="true"`. Charts: long description or table.
19. Audio: transcript. Video: captions, transcript, audio description. Silent video: text or audio description (WCAG 1.2.1 to 1.2.5).
20. Hide for sight only with a utility (last resort), for speech only with `aria-hidden`, for all with `hidden` or `display: none`.
21. Give form controls a lasting label, with a linked hint above the field so autofill does not cover it. Use `autocomplete` (WCAG 1.3.5) and `required`. No context change on focus or input.
22. Live regions: assertive for urgent problems, polite for status, none for a character count; 1 of each for text not visible. Debounce, delay a little when other speech is likely, use `<progress>` not "loading" text, and never write to an inert part.
23. Modal: `<dialog>` with `showModal()` and no focus trap code. Custom overlay: dialog role, `inert` outside only, focus moved in and returned.
24. Test with tools, keyboard, then JAWS and Chrome, NVDA and Firefox, Narrator and Edge, VoiceOver and Safari, TalkBack and Chrome. A 100% score proves no usability; tools can miss `ElementInternals`, so inspect the accessibility tree.

Example:

```html
<style>.visually-hidden:not(:active, :focus-within) { position: absolute; inline-size: 1px; block-size: 1px; padding: 0; border: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }</style>
<header><a class="visually-hidden" href="#top">Skip to content</a></header>
<main><h1 id="top" tabindex="-1">Orders</h1></main>
```

Fallback: none is needed for native semantics. Feature test newer parts, for example `'inert' in HTMLElement.prototype`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: html/html, html/accessible-web-components, accessibility/accessible-generated-content, accessibility/accessible-error-announcement, visual-design/color, visual-design/typography, ui-behaviors/motion

## accessibility/accessible-error-announcement

Use when: a form shows errors from native validation and screen reader users must get them at the same moment.

Rules:

1. Show errors with `:user-invalid`. `:invalid` matches an empty required field before interaction.
2. Set `aria-invalid` with the pseudo-class. It has no event, so check on `blur`, `change`, `input` and `invalid`. Start at `"false"`: without it, Firefox and Safari report an untouched required field at load, and Chromium needs an explicit `"true"` after interaction.
3. Keep the error id in a data attribute and add it to `aria-describedby` only while the error shows, because hidden referenced text is announced. Keep other ids.
4. Use 1 polite region, made before use. Announce label plus error about 500 ms after blur or change, when next-field speech is complete. An error element is no live region; one that becomes visible is not announced reliably.
5. After a failed submit, focus the first invalid field, or a summary (heading and links) in a long form. Native validation does this; with `novalidate`, do it yourself. Do not also announce these errors.
6. Listen for `blur` and `invalid` in capture. `invalid` also reports untouched fields. After `reset`, update in a later task.
7. Announce an error once, and clear region and timer when that field is corrected. Do not change an `aria-invalid="true"` that another source set.
8. Drop `aria-hidden` parts from spoken text and replace a labelled image with its label.

Example: markup is `<label>`, then `<input aria-invalid="false" data-error="id">`, then the error; `input:user-invalid + .error` shows it.

```js
const region = Object.assign(document.createElement('div'), { className: 'visually-hidden', ariaLive: 'polite' });
document.body.append(region);
let timer, pending, own = new WeakSet(), said = new WeakSet();
function sync(field, type) {
  const error = document.getElementById(field.dataset?.error ?? '');
  if (!error || (field.ariaInvalid === 'true' && !own.has(field))) return;
  const bad = field.matches(':user-invalid'), op = bad ? 'add' : 'delete';
  const ids = new Set((field.getAttribute('aria-describedby') ?? '').match(/\S+/g));
  own[op](field); ids[op](error.id); field.ariaInvalid = String(bad); field.setAttribute('aria-describedby', [...ids].join(' '));
  if (bad && (type === 'input' || said.has(field))) return;
  said[op](field);
  if (bad || pending === field) { clearTimeout(timer); region.textContent = ''; pending = null; }
  if (!bad || (type !== 'blur' && type !== 'change')) return;
  const copy = error.cloneNode(true);
  copy.querySelectorAll('[aria-hidden="true"], img, [role="img"]').forEach((n) => n.replaceWith(n.ariaHidden === 'true' ? '' : n.ariaLabel ?? n.alt ?? ''));
  pending = field;
  timer = setTimeout(() => { region.textContent = `${field.labels?.[0]?.textContent ?? ''} ${copy.textContent}`; }, 500);
}
for (const type of ['blur', 'change', 'input', 'invalid']) document.addEventListener(type, (e) => setTimeout(sync, 0, e.target, type), true);
document.addEventListener('reset', (e) => setTimeout(() => { for (const f of e.target.elements) sync(f, 'reset'); }));
```

Fallback: if `CSS.supports('selector(:user-invalid)')` is false, keep interaction and blur flags per field in a `WeakMap`, and set a class when both are true or on `invalid`. Use `validity.valid`, because `checkValidity()` fires an event. Combine both in `:is(:user-invalid, .is-invalid)`; a plain list with an unknown selector is dropped.

Support: Widely available, Baseline since 2023-11-02, as of 2026-11. Chrome and Edge 119, Firefox 88, Safari 16.5.

See also: css/style-parent-with-has, forms/required-feedback, accessibility/accessibility

## accessibility/accessible-generated-content

Use when: CSS `content` adds a glyph, icon or text.

Rules:

1. Put meaningful text, state and instructions in the DOM, not in `content` (WCAG failure F87).
2. Give an alternative only when it differs from the main value and is not in the DOM; a repeated label is read twice.
3. Use an empty alternative to silence decorative text.
4. Do not use an empty alternative on an image. A generated image is already presentational.
5. Do not describe an emoji with its official name. A different meaning is acceptable.

Example:

```css
.external::after {
  content: "\2197";
  content: "\2197" / "";
}
```

Fallback: the single-value `content` before the one with the slash; old browsers drop the second. An image then has no alternative, so if the label is necessary, use hidden text or `aria-label` in the DOM. Feature test: `@supports (content: "x" / "y")`.

Support: Newly available, Baseline since 2024-07-09, as of 2026-11. Chrome 77, Edge 79, Firefox 128, Safari 17.4.

See also: accessibility/accessibility, css/css

## accessibility/respect-os-text-scale

Use when: page text must follow the text size that the user set in the operating system.

Rules:

1. Put `<meta name="text-scale" content="scale">` in the head. The browser then scales the root font size, so `1rem` follows the system.
2. Use `rem` and `em` for text and text-related spacing, with a unitless line height such as 1.5.
3. Do not set the font size of `:root` or `html` in any unit. Set a base on `body` only when you need a different size.
4. Do not also multiply by `env(preferred-text-scale)`; text then scales twice.
5. Give fluid text a font-relative part and limits, with a ratio at or below 2.5, so it can still grow.
6. Use content-driven layout, container queries or `em` media queries, not pixel breakpoints.
7. Let text boxes grow: a minimum height, no fixed or low maximum height, and no `nowrap` on sentences.
8. Test at 200% text and at 320 CSS px width (400% zoom of 1280px), with no clipping, overlap or 2-direction scroll, except where essential.
9. Fixed spacing that does not depend on text is fine if scaled text stays complete.

Example:

```html
<head>
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="text-scale" content="scale">
  <title>Plans</title>
  <style>
    body { line-height: 1.5; padding: 1rem; }
    h1 { font-size: clamp(2rem, 1.25rem + 2vw, 4rem); }
    .cards { display: grid; gap: 1rem; grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr)); }
    .card { min-block-size: 8rem; }
  </style>
</head>
```

Fallback: the browser default size applies (usually 16px), and page zoom and pinch zoom still work. The meta element has no feature test, and none is needed, because unsupporting browsers ignore it.

Support: Limited availability, as of 2026-11. Chrome and Edge 146 (2026-03). Not in Firefox or Safari.

See also: css/fluid-scaling, css/responsive-design, user-experience/form-factor-adaptation
