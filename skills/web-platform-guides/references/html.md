# HTML guides

Support data is as of 2026-11.

## html/accessible-web-components

Use when: a custom element needs a role, state, focus behavior or a label relation across a shadow boundary.

Rules:

1. Put native semantic elements in the shadow template first. Use ARIA only for what is missing.
2. Set the default role and state through `ElementInternals`. The host gets no attributes, and the consumer can override with attributes.
3. If the host is the control, add it to the tab order in `connectedCallback`, only when the consumer gave no `tabindex`. In the constructor, `createElement` throws.
4. Handle click and the keys of the role. A switch reacts to Space and prevents the page scroll.
5. Do not put `tabindex` on a host without interaction, because it makes an empty tab stop.
6. If a control in the shadow tree owns the semantics, use `delegatesFocus: true`. Host focus, and label clicks for a form-associated element, go to the inner control. The host still matches `:focus`.
7. Do not combine `delegatesFocus` with a role or state on the host; focus skips that state.
8. For focus moved by script, set `tabindex="-1"` on the target, then call `focus()`.
9. Keep an id reference in 1 tree. Across a boundary it fails with no error.
10. Use element-reference properties such as `ariaLabelledByElements` only outward, from a shadow tree to the light DOM or an outer tree. Inward relations are the Reference Target proposal, not widely available.
11. If neither works, put label and control in 1 tree. Use `aria-label` last.

Example:

```js
class ToggleSwitch extends HTMLElement {
  #internals = this.attachInternals();
  constructor() {
    super();
    this.#internals.role = 'switch';
    this.#internals.ariaChecked = 'false';
    this.addEventListener('click', () => this.toggle());
    this.addEventListener('keydown', (event) => {
      if (event.key === ' ') event.preventDefault();
      if (event.key === ' ' && !event.repeat) this.toggle();
    });
  }
  connectedCallback() { if (!this.hasAttribute('tabindex')) this.tabIndex = 0; }
  toggle() { this.#internals.ariaChecked = String(this.#internals.ariaChecked !== 'true'); }
}
customElements.define('toggle-switch', ToggleSwitch);
```

Fallback: without the ARIA mixin (feature test `'ariaChecked' in ElementInternals.prototype`), set role and state attributes on the host. Without element references (`'ariaLabelledByElements' in Element.prototype`), use ids in the same tree, and `aria-label` across trees.

Support (as of 2026-11): ARIA attribute reflection Widely available, Baseline since 2023-10-24 (Chrome and Edge 103, Firefox 119, Safari 16.4). `ariaLabelledByElements` Newly available, 2025-04-04 (Chrome and Edge 135, Firefox 136, Safari 16.4).

See also: html/custom-elements, html/form-associated-custom-elements, html/shadow-dom, accessibility/accessibility

## html/custom-elements

Use when: you write a class for a custom tag.

Rules:

1. Make `connectedCallback` safe to repeat, because it runs at each insertion. Remove global listeners, timers and observers in `disconnectedCallback`, and permit re-insertion.
2. Define `connectedMoveCallback` when setup is costly. `moveBefore()` calls it in place of disconnect and connect, so state, focus and playback survive.
3. Call `super()` before `this`. Do not need children in the constructor, where none can exist. React to `slotchange` and `attributeChangedCallback`; children can be incomplete in `connectedCallback`.
4. Finish hooks and `observedAttributes` before `define()`, which reads them once. On upgrade, read the attributes that exist, because the element can precede its class.
5. Hide undefined elements with `visibility: hidden`, not only `opacity: 0`, which leaves invisible tab stops (WCAG 2.4.7). Reveal after about 2s in case the script fails, and limit the guard to the element or subtree.
6. Convert attribute strings on read. A boolean attribute is true when present. Store simple strings in the attribute, and rich data in a JS field with only what others must see reflected.
7. Observe only attributes that change output, and compare old and new values to stop loops.
8. Set accessible and visible state from 1 store on every path: upgrade, attribute, property, user action (WCAG 4.1.2).
9. Update only changed nodes. If you replace the focused node, focus moves to the body (WCAG 2.4.3).
10. Use `:state()` for runtime style flags: they are not in the DOM and are read-only outside. Use an attribute when markup must set the state, because flags do not survive reload or server rendering.
11. Also set ARIA state, use text and announce results; custom states are invisible to assistive technology (WCAG 1.4.1, 4.1.3).
12. Do not shadow globals such as `title`, `style`, `id`, `role` or `ariaLabel`. `disabled` does only what the class implements.
13. If `:host` sets `display`, also hide `:host([hidden])`, because the host rule beats the browser default.
14. Name the tag in lowercase with a hyphen, the property in lower camel case and the attribute in matching lowercase. `#` fields are not reachable from subclasses; a symbol key is.
15. Build interaction from native elements, or supply role, state and focus. Hide decorative elements with `aria-hidden="true"`.

Example:

```js
class AsyncButton extends HTMLElement {
  #internals = this.attachInternals();
  async run(action) {
    const { states } = this.#internals;
    if (states.has('busy')) return;
    for (const name of ['ok', 'error']) states.delete(name);
    states.add('busy'); this.#internals.ariaBusy = 'true';
    try { await action(); states.add('ok'); } catch { states.add('error'); }
    finally { states.delete('busy'); this.#internals.ariaBusy = 'false'; }
  }
}
customElements.define('async-button', AsyncButton);
```

Fallback: the delayed reveal of rule 5. Feature tests: `'moveBefore' in Element.prototype`, `'states' in ElementInternals.prototype`. The example shows the state logic; wire `run()` to a native `<button>`.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: html/web-components, html/accessible-web-components, html/styling-web-components, html/prerendering-custom-elements

## html/form-associated-custom-elements

Use when: a custom control must submit a value with a form and take part in validation.

Rules:

1. Declare `static formAssociated = true`; the form methods do not work without it. Call `setFormValue()` on each value change, with `FormData` for several values. Do not add a hidden input.
2. Call `setValidity()` with flags, a message and an anchor element; an empty flags object clears it. Validate also on connect, when `required` is readable.
3. Implement `formResetCallback`, `formDisabledCallback` and `formStateRestoreCallback`, because the browser calls only these. In the disabled callback, disable inner controls. Do not set `disabled` on the host, or it stays disabled after the fieldset is enabled. The host matches `:disabled` by itself.
4. Test `:user-valid` and `:user-invalid` before use; they are inconsistent for these elements. Dispatch `input` (`InputEvent`) for each user change and `change` (`Event`) on commit.
5. Give the host a role and state through internals. Do not set an accessible name there unless the element has its own visible label; it can override a `<label>`.

Example:

```js
class RatingInput extends HTMLElement {
  static formAssociated = true;
  #internals = this.attachInternals();
  #root = this.attachShadow({ mode: 'open', delegatesFocus: true });
  constructor() {
    super();
    this.#internals.role = 'group';
    this.#root.innerHTML = '<select aria-label="Rating"><option></option><option>1</option><option>2</option></select>';
    this.#root.addEventListener('input', (event) => { event.stopPropagation(); this.value = event.target.value; this.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true })); });
    this.#root.addEventListener('change', () => this.dispatchEvent(new Event('change', { bubbles: true })));
  }
  get value() { return this.#root.firstElementChild.value; }
  set value(next) {
    const select = Object.assign(this.#root.firstElementChild, { value: next });
    const missing = this.hasAttribute('required') && !select.value;
    this.#internals.setFormValue(select.value);
    this.#internals.setValidity({ valueMissing: missing }, missing ? 'Choose a rating.' : '', select);
  }
  connectedCallback() { this.value = this.value; }
  formResetCallback() { this.value = ''; } formStateRestoreCallback(state) { this.value = state; }
  formDisabledCallback(disabled) { this.#root.firstElementChild.disabled = disabled; }
}
customElements.define('rating-input', RatingInput);
```

Fallback: feature test `'attachInternals' in HTMLElement.prototype && 'setFormValue' in ElementInternals.prototype`. If false, synchronise a visually hidden native input.

Support: Baseline Widely available, Baseline since 2023-03-27, as of 2026-11. Chrome 77, Edge 79, Firefox 98, Safari 16.4.

See also: html/accessible-web-components, html/custom-elements, forms/form-basics

## html/html

Use when: you write or review page markup.

Rules:

1. Use the standard doctype, page `lang`, `lang` on foreign parts and a responsive viewport that permits zoom.
2. Use 1 `<h1>` per view (a modal can have its own), no skipped levels, and at most 1 banner, main and contentinfo landmark.
3. Use `<button>` for actions, `<a>` for URLs and `type="button"` for non-submit buttons in forms. Give each control a name and fitting role.
4. Prefer native elements to ARIA. Never hide or strip focusable elements or their ancestors. Write boolean attributes without a value.
5. Hide decorative SVG and use empty `alt` for decorative images. Name informative graphics, and give complex ones a full text equivalent.
6. Keep `<blockquote>` for quotations and `<cite>` for work titles. Use `<figure>` for captioned units, with the caption first or last.
7. Put `<code>` in `<pre>`. If it scrolls, add `tabindex="0"`, region role and a name, for keyboard users.
8. Give the LCP image high `fetchpriority` and no lazy loading; preload a CSS background LCP image. Lazy-load off-screen images and iframes, set dimensions, and use low priority for trackers and later slides.
9. Use `srcset` for sizes and `<picture>` for format or crop.
10. Modal: `showModal()`, a visible close control, optional `closedby="any"`; `method="dialog"` returns the button value. Do not call `showModal()` on a popover element; a declarative dialog with `popover="auto"` is valid.
11. Temporary non-modal UI is a popover, inline expansion is `<details>`, and an interruption that needs an answer is a dialog.
12. Put `<summary>` first, with a visible state cue that has no text, and no links or buttons in it. Equal `name` values make an exclusive group; wrap it in a named section. If the heading matters, use a heading with an `aria-expanded` button.
13. Do not use `title` for tooltips; the keyboard cannot reach it.
14. Use `inert` on hidden or covered regions with a visual cue. Return focus when its item goes away, and move focus only on a user action.
15. No positive `tabindex` and no CSS reorder of interactive items. Use `preventScroll` only when the target stays visible.
16. Give personal fields specific `autocomplete` with matching `type` and `inputmode`; `current-password` to sign in, `new-password` for a new one, never `off` on credentials, address, payment or contact.
17. Use `form` to link a remote control. Avoid `<datalist>` when styling or screen readers matter.
18. Video: dimensions, poster, captions, native controls. Background video: muted, no `controls`, hidden from assistive technology, with a user playback control. No automatic audio without a control (WCAG 1.4.2).
19. Use inline `style` only for custom properties and no inline handlers. Colour is never the only signal.

Example:

```html
<!doctype html>
<html lang="en">
  <head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Field notes</title></head>
  <body>
    <header><nav aria-label="Main"><ul><li><a href="/">Home</a></li></ul></nav></header>
    <main><h1>Field notes</h1><search><form action="/find"><label for="q">Find</label><input id="q" name="q"><button>Search</button></form></search><article><h2>Rain</h2></article></main>
    <footer><p>Updated daily</p></footer>
  </body>
</html>
```

Fallback: feature test each newer part, for example `'popover' in HTMLElement.prototype`. See ui-behaviors/declarative-dialog-popover-control for substitutes.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: accessibility/accessibility, forms/form-basics, ui-behaviors/declarative-dialog-popover-control, performance/optimize-image-priority

## html/prerendering-custom-elements

Use when: a server must send component markup that looks correct before JS runs.

Rules:

1. Put `<template shadowrootmode="open">` before all other children of the host. The parser makes the root and removes the template.
2. In the constructor, use an existing root and make one only when none exists.
3. Attach listeners to existing nodes once. `connectedCallback` runs again after a move, so guard it.
4. Do not render again at upgrade; that discards server nodes and flashes.
5. Put component CSS in the template as `<style>` or `<link>`, so the first paint is correct.
6. Use `:not(:defined)` page rules only for instances without server markup. `:host` cannot match from the page.
7. To serialise, attach the root with `serializable: true` and call `getHTML({ serializableShadowRoots: true })`.

Example:

```html
<note-box>
  <template shadowrootmode="open">
    <style>:host { display: block; border: 1px solid; }</style>
    <button type="button">Hide</button>
    <div><slot></slot></div>
  </template>
  <p>Stored on the server.</p>
</note-box>
<script type="module">
  const markup = '<style>:host { display: block; border: 1px solid; }</style><button type="button">Hide</button><div><slot></slot></div>';
  customElements.define('note-box', class extends HTMLElement {
    constructor() {
      super();
      if (!this.shadowRoot) this.attachShadow({ mode: 'open', serializable: true }).innerHTML = markup;
      const body = this.shadowRoot.querySelector('div');
      const button = this.shadowRoot.querySelector('button');
      button.addEventListener('click', () => { body.hidden = !body.hidden; });
    }
  });
</script>
```

Fallback: feature test `Object.hasOwn(HTMLTemplateElement.prototype, 'shadowRootMode')`. If false, build the root from the same template during upgrade.

Support: Declarative Shadow DOM Widely available, Baseline since 2024-02-20, as of 2026-11. Chrome and Edge 111, Firefox 123, Safari 16.4.

See also: html/shadow-dom, html/custom-elements

## html/shadow-dom

Use when: you make a shadow tree, clone a template or accept slotted content.

Rules:

1. Use an open root, so scripts, tools and hydration can reach it. Delegate focus when the component wraps controls.
2. Parse a template once at module scope and deep-clone its content per instance. Repeated `innerHTML` is slower.
3. Keep the tree flat; deep nodes and roots cost style and layout time.
4. Remember that white-space text nodes count as default slot content.
5. Remember that `:first-child` and `:last-child` in `::slotted()` use light DOM order, not slot order.
6. Use `slotchange` to learn that children arrived, also for the first assignment.
7. Choose the style store: `<style>` is simple but repeats per instance; a link caches but can flash; an adopted sheet is shared and best for many instances, needs JS and has no `@import`.

Example:

```js
const template = document.createElement('template');
template.innerHTML = '<header><slot name="header"></slot></header><slot></slot>';
const sheet = new CSSStyleSheet();
sheet.replaceSync(':host { display: block; } :host(:not([has-header])) header { display: none; }');
class PanelBox extends HTMLElement {
  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    root.adoptedStyleSheets = [sheet];
    root.append(template.content.cloneNode(true));
    const slot = root.querySelector('slot[name="header"]');
    slot.addEventListener('slotchange', () => {
      this.toggleAttribute('has-header', slot.assignedElements().length > 0);
    });
  }
}
customElements.define('panel-box', PanelBox);
```

Fallback: feature test `'adoptedStyleSheets' in Document.prototype`; if false, clone a `<style>` into each root.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: html/web-components, html/prerendering-custom-elements, html/styling-web-components

## html/styling-web-components

Use when: a component must be themed from outside, or must style its host, slotted or wrapped native content.

Rules:

1. Use custom properties with fallbacks as the main theme interface, because inherited values reach a shadow tree.
2. Do not set the public property on `:host`. Set a private alias there that reads the public one, and use the alias inside, so consumers can theme.
3. Do not use `:host-context()`. Only Chromium has it and it has no future.
4. Remember that `::slotted()` reaches only top-level slotted nodes and loses to page rules. Use `!important` there only for structure.
5. Expose few named parts and forward nested ones with `exportparts`. Custom properties give limited values; parts give free styling.
6. Set `font: inherit` and usually `color: inherit` on a wrapped native control, which does not inherit font.
7. Style the inner control too, because `:host` box styles do not reach it.
8. Avoid `display: contents` on the host with `all: inherit` inside: it removes browser defaults and gives the host zero client rectangles, so anchoring fails.
9. Style internal state with `:host(:state(x))` inside and `tag:state(x)` outside. Only the component can set it.
10. Treat `@layer` names in a shadow root as separate from page layers.
11. Set `display: block` on the host for size containment; custom elements are inline by default.

Example:

```css
:host {
  display: block;
  container-type: inline-size;
  --_accent: var(--button-accent, #0b5cad);
}
:host([hidden]) { display: none; }
button { font: inherit; color: #ffffff; background: var(--_accent); }
@container (min-width: 20rem) {
  button { padding-inline: 2rem; }
}
```

```html
<template shadowrootmode="open"><button part="button" type="button"><slot></slot></button></template>
```

Fallback: inherited custom properties work everywhere. Feature test for parts: `CSS.supports('selector(::part(x))')`; for custom states: `CSS.supports('selector(:state(x))')`.

Support (as of 2026-11): Shadow parts Widely, 2020-07-28. Cascade layers Widely, 2022-03-14. Size container queries Widely, 2023-02-14. `:host-context()` Limited: Chrome 54, Edge 79; not Firefox or Safari.

See also: html/custom-elements, html/shadow-dom, css/size-aware-styling, css/design-token-reactivity

## html/web-components

Use when: you decide whether to build a custom element, and which of its parts to use.

Rules:

1. Build one only for encapsulated state, a script interface, or behavior that a native element cannot express. Appearance alone is no reason.
2. Do not rebuild a native control. If a wrapper is necessary, put the real control in it.
3. In an app with a framework component model, use that model. A custom element fits shared primitives, embeds and plain HTML output.
4. For static markup, use HTML, CSS or a server partial. For small interaction in much markup, let a small element enhance the markup.
5. Extend a native element until the workaround is harder to maintain than a component. A small script is no reason to replace it, so start light and promote later.
6. Use a lowercase tag name with a hyphen, and call `super()` first.
7. Use semantic elements in the template. Slotted content keeps its own role.
8. Keep ARIA id references in 1 tree, because they do not cross the boundary.
9. Use open roots. A closed root hides content from tests and accessibility tools.
10. Do not use customised built-ins (`is`). Safari will not implement them.

Example: a favourite toggle qualifies, because it keeps state, has a style hook and fires `change`. A button that only changes colour on press does not; use CSS.

```js
class FavoriteToggle extends HTMLElement {
  #button;
  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open', delegatesFocus: true });
    root.innerHTML = '<button part="button" type="button" aria-pressed="false">Favorite</button>';
    this.#button = root.querySelector('button');
    this.#button.addEventListener('click', () => {
      this.pressed = !this.pressed;
      this.dispatchEvent(new Event('change', { bubbles: true }));
    });
  }
  get pressed() { return this.#button.getAttribute('aria-pressed') === 'true'; }
  set pressed(on) { this.#button.setAttribute('aria-pressed', String(Boolean(on))); }
}
customElements.define('favorite-toggle', FavoriteToggle);
```

Fallback: feature test `'customElements' in window`. Light-DOM content must be usable before the class loads.

Support: no Baseline data for this topic as a whole, as of 2026-11. Check each feature.

See also: html/custom-elements, html/shadow-dom, html/prerendering-custom-elements, html/styling-web-components, html/form-associated-custom-elements, html/accessible-web-components
