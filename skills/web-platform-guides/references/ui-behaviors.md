# UI behaviors

Support data is dated 2026-11. Read 1 guide at a time.

## ui-behaviors/2d-panning

Use when: a scroll area overflows on both axes (map, zoomed image, node canvas, large grid) and the user must pan freely in all directions.

Rules:
1. Set `scroll-axis-lock: none` on the element that scrolls; the default `auto` can hold a gesture on its first axis until it ends.
2. Do not set it on a wrapper; the property does not inherit, so a 1-axis panel inside the canvas keeps its normal lock.
3. Add `overscroll-behavior: contain` or `none`; a pan at the edge must not scroll the page, go back in history or refresh.
4. Give the container `tabindex="0"`, a role, a name and a focus ring; without a focusable child, Arrow keys cannot reach it.
5. Keep the default lock on 1-axis lists and articles; there it stops sideways drift.
6. Do not set `touch-action` where the property is supported; it removes native touch scroll and does nothing for a wheel or trackpad.
7. Pan with `scrollLeft` and `scrollTop`, not a transform; a transform loses scrollbars, clamping, Arrow keys, scroll events and scroll-driven animation.

Example:
```html
<style>
  .map { block-size: 60vh; overflow: auto; scroll-axis-lock: none; overscroll-behavior: contain; }
  .map:focus-visible { outline: 3px solid; outline-offset: -3px; }
  .map-plane { inline-size: 3000px; block-size: 2000px; }
</style>
<div class="map" tabindex="0" role="region" aria-label="Campus map">
  <div class="map-plane"></div>
</div>
<script>
  const map = document.querySelector('.map');
  if (!CSS.supports('scroll-axis-lock', 'none')) {
    map.addEventListener('wheel', (event) => {
      if (event.ctrlKey) return;
      event.preventDefault();
      map.scrollLeft += event.deltaX;
      map.scrollTop += event.deltaY;
    }, { passive: false });
  }
</script>
```

Fallback: test `CSS.supports('scroll-axis-lock', 'none')`. The simplest choice is nothing, because both axes still scroll with the lock. The script choice cancels `wheel` as in the example (a `ctrlKey` wheel is a zoom). To drag-pan also, on a primary `pointerdown` with button 0 that is not on a scrollbar (compare with `clientWidth` and `clientHeight`), call `setPointerCapture()` and subtract the movement from the scroll offsets. Only with that drag script, set `touch-action: pinch-zoom` in `@supports not (scroll-axis-lock: none)`; `none` would block zoom (WCAG 1.4.4). The cost is main-thread scroll and no touch momentum.

Support: `scroll-axis-lock`: limited, Chrome 153 (2026-09); not in Edge, Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/drag`, `ui-behaviors/scroll-snap-realtime-feedback`.

## ui-behaviors/anchor-positioning-tab-underline

Use when: an underline or dot must slide from the old active tab to the new active tab on the same page. It does not work when a tab loads a new page.

Rules:
1. Draw the indicator as a pseudo-element of the list; it is decoration and needs no DOM node.
2. Give `anchor-name` to the active item only and put the same dashed name in `position-anchor`; a change of the active class then moves the line.
3. Set the insets from `anchor()`, not `position-area`; `position-area` cannot transition.
4. Use `self-start` and `self-end`, not `start` and `end`; they follow the writing mode of the indicator, so a right-to-left list in a left-to-right page stays correct.
5. Draw the line with a border; forced colors mode removes a background and a box shadow.
6. Put the `inset` transition inside the no-preference query; users who reduce motion get an instant move.
7. Set `aria-current` or `aria-selected` also; the line is not a state for assistive technology.

Example:
```html
<style>
  .tabs { position: relative; display: flex; gap: 1rem; list-style: none; padding: 0; }
  .tabs .active { anchor-name: --active-tab; }
  .tabs::before {
    content: ""; position: absolute; position-anchor: --active-tab;
    inset-block-start: calc(anchor(self-end) + 0.1lh);
    inset-inline-start: anchor(self-start);
    inset-inline-end: anchor(self-end);
    border-block-end: 0.25lh solid;
  }
  @media (prefers-reduced-motion: no-preference) { .tabs::before { transition: inset 0.2s; } }
  @supports not (position-anchor: --x) {
    .tabs::before { content: none; }
    .tabs .active { border-block-end: 0.25lh solid; }
  }
</style>
<nav aria-label="Reports">
  <ul class="tabs">
    <li class="active"><a href="#week" aria-current="page">Week</a></li>
    <li><a href="#month">Month</a></li>
  </ul>
</nav>
```

Fallback: `@supports not (position-anchor: --x)` removes the pseudo-element and puts a static border on the active item. A browser that places the line but cannot animate `anchor()` moves it at once and needs no code.

Support: anchor functions: newly available, Baseline 2026-01-13 (Chrome/Edge 125, Firefox 147, Safari 26). Animation of anchor values: limited, Chrome/Edge 125 and Safari 26; not in Firefox. As of 2026-11.

See also: `ui-behaviors/same-document-transitions`.

## ui-behaviors/animate-element-entry-exit

Use when: an element must animate when it appears or goes away (a `display` change, DOM insertion or DOM removal).

Rules:
1. Write 3 states: visible values on the base rule, entry values in `@starting-style`, exit values on the hidden state; each direction needs its own start or end.
2. Use `@starting-style` for entry only; no transition runs on the first style of an element, and the rule has no effect on exit.
3. Put `display` in the transition list with `transition-behavior: allow-discrete`; else the element goes away at once.
4. Write `transition-behavior` after the shorthand as its own declaration; the shorthand resets it, and an old browser drops a shorthand that holds `allow-discrete`.
5. Add `overlay` to the list for a top-layer element; it must stay on top until the exit ends.
6. To remove a node, start the exit, wait for its animations, then call `remove()`; `remove()` alone starts no transition. Use `allSettled` because an animation can be cancelled, and limit the wait because an endless one never finishes.
7. For reduced motion, remove movement in all 3 states and keep a 0.1 s fade; a state left out still moves.

Example:
```html
<style>
  .toast { opacity: 1; translate: 0; transition: opacity 0.4s, translate 0.4s, display 0.4s; transition-behavior: allow-discrete; }
  @starting-style { .toast { opacity: 0; translate: 0 20px; } }
  .toast[hidden] { display: none; opacity: 0; translate: 0 20px; }
  @media (prefers-reduced-motion: reduce) {
    .toast, .toast[hidden] { translate: 0; transition-duration: 0.1s; }
    @starting-style { .toast { translate: 0; } }
  }
</style>
<script>
  async function removeAnimated(element) {
    element.hidden = true;
    const ends = element.getAnimations().map((animation) => animation.finished);
    const limit = new Promise((resolve) => setTimeout(resolve, 2000));
    await Promise.race([Promise.allSettled(ends), limit]);
    element.remove();
  }
</script>
```

Fallback: Firefox reports `allow-discrete` in `CSS.supports()` but does not transition `display` (bug 1882408), so test by behavior. When `document.body` exists, add a probe with an important inline 1 s discrete transition on `display`, read its style, set `display: none` and read the computed value. `block` means support. Remove the probe and cache the result. Without support, set a closing data attribute that has the exit values but keeps the box, wait for the animations, then set `hidden` only if that attribute is still there (a new show call can remove it).

Support: `@starting-style`: newly available, Baseline 2024-08-06 (Chrome/Edge 117, Firefox 129, Safari 17.5). `transition-behavior`: same date (Safari 17.4). Transition of `display`: limited, Chrome/Edge 117, Safari 18; not in Firefox. As of 2026-11.

See also: `ui-behaviors/animate-to-from-top-layer`, `ui-behaviors/same-document-transitions`, `ui-behaviors/motion`.

## ui-behaviors/animate-to-from-top-layer

Use when: a `<dialog>`, a popover or its backdrop must animate when it opens and closes.

Rules:
1. Put `display` and `overlay` in the transition list; `overlay` keeps the element in the top layer until the exit ends, so nothing clips or covers it.
2. Write `transition-behavior: allow-discrete` after the shorthand; the shorthand resets it.
3. Put final values on the open selector and closed values plus the transition on the base selector; exit is the transition to the base and ignores `@starting-style`.
4. Put `@starting-style` in or after the open rule; it adds no specificity, so order decides.
5. Give `::backdrop` its own transition list, open value and starting value; it does not follow its element.
6. Scale only with no motion preference, and shorten the fade from 0.3 s to 0.1 s for reduced motion; a short fade is safe, movement is not.

Example:
```css
dialog, [popover] { opacity: 0; transition: opacity 0.3s, scale 0.3s, display 0.3s, overlay 0.3s; transition-behavior: allow-discrete; }
dialog[open], [popover]:popover-open { opacity: 1; }
@starting-style { dialog[open], [popover]:popover-open { opacity: 0; } }
@media (prefers-reduced-motion: no-preference) {
  dialog, [popover] { scale: 0.9; }
  dialog[open], [popover]:popover-open { scale: 1; }
  @starting-style { dialog[open], [popover]:popover-open { scale: 0.9; } }
}
dialog::backdrop, [popover]::backdrop {
  background-color: rgb(0 0 0 / 0);
  transition: background-color 0.3s, display 0.3s, overlay 0.3s;
  transition-behavior: allow-discrete;
}
dialog[open]::backdrop, [popover]:popover-open::backdrop { background-color: rgb(0 0 0 / 0.4); }
@starting-style { dialog[open]::backdrop, [popover]:popover-open::backdrop { background-color: rgb(0 0 0 / 0); } }
@media (prefers-reduced-motion: reduce) {
  dialog, [popover], dialog::backdrop, [popover]::backdrop { transition-duration: 0.1s; }
}
```

Fallback: entry works without `overlay`. Exit needs `CSS.supports('overlay', 'auto')` and real `display` transitions. Firefox reports `allow-discrete` but does not animate `display` (bug 1882408), so probe an element: its computed `display` must still be `block` after a change to `none`. Run the probe when the body exists. If 1 is missing, write the open selector with `:not([data-closing])`, set that attribute, wait for `getAnimations({ subtree: true })` (limit 2 s), then call `close()` or `hidePopover()`. Cancel the dialog `cancel` event and use the same function, so Escape animates. Popover light dismiss and `popovertarget` stay instant, because `beforetoggle` can be cancelled only on open. If `HTMLElement.prototype` has no `popover`, load `@oddbird/popover-polyfill`, use `setAttribute()` until it loads, match `:is(:popover-open, .\:popover-open)`, and hide closed popovers in `@supports not selector(:popover-open)`.

Support: `@starting-style` and `transition-behavior`: newly available, Baseline 2024-08-06. `overlay`: limited, Chrome/Edge 117; not in Firefox, Safari. `display` transition: limited, Chrome/Edge 117, Safari 18. Popover: newly available, Baseline 2025-01-27 (Chrome/Edge 116, Firefox 125, Safari 17, iOS 18.3). As of 2026-11.

See also: `ui-behaviors/animate-element-entry-exit`, `ui-behaviors/persistent-top-layer-ui`, `ui-behaviors/declarative-dialog-popover-control`.

## ui-behaviors/carousel-snap-highlights

Use when: the item at the snap point of a horizontal scroller must look different, as decoration only.

Rules:
1. Make each snap target a scroll-state container and style a child of it; a container query cannot style its own container.
2. Query the axis that scrolls; another axis never matches.
3. Put the transition outside the query; it must run in both directions.
4. Show the effect only with no motion preference, and turn all of it off if the color change is strong; it can flash.
5. Do not use the snapped state as selection or focus; it is not in the accessibility tree. Make the focus ring look different, with 3:1 contrast.
6. Avoid interactive items in the scroller; focus can scroll it and change the snapped item.
7. Keep full contrast on items that are not snapped; faded text is hard to read.
8. Make the scroller focusable with a role and a name; keyboard users must scroll it.
9. Do not use this for a 1-slide carousel; that needs a tab-like pattern with keyboard operation, pause, name, role and state.

Example:
```html
<style>
  .strip { display: flex; overflow-x: auto; scroll-snap-type: x mandatory; list-style: none; }
  .strip li { flex: 0 0 60%; scroll-snap-align: center; container-type: scroll-state; }
  .card { transition: scale 0.4s, box-shadow 0.4s; }
  @media (prefers-reduced-motion: no-preference) {
    @container scroll-state(snapped: x) { .card { scale: 1.15; box-shadow: 0 4px 16px rgb(0 0 0 / 0.3); } }
  }
</style>
<div role="region" aria-label="Featured photos" tabindex="0" class="strip">
  <ul style="display: contents">
    <li><div class="card">Harbor</div></li>
    <li><div class="card">Forest</div></li>
  </ul>
</div>
```

Fallback: without support all items stay readable with no highlight. If the highlight is necessary and `CSS.supports('container-type', 'scroll-state')` is false, use an `IntersectionObserver` with the scroller as `root` and `rootMargin: '0px -49%'`, so only the center 2% counts, and toggle a class on the item.

Support: scroll-state queries: limited, Chrome/Edge 144 (2026-01); not in Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/scroll-snap-realtime-feedback`, `ui-behaviors/scroll-snap-state-sync`.

## ui-behaviors/consistent-cross-document-transitions

Use when: a view transition between 2 pages starts before the new page has its styles, scripts or key elements, and so it shows a blank or wrong state.

Rules:
1. Opt in with `@view-transition { navigation: auto; }` on both pages and set `none` for reduced motion; 1 page alone does not animate.
2. Put necessary stylesheets in the head, where they block rendering; a stylesheet that a script adds needs `blocking="render"`.
3. Add `blocking="render"` to an async, defer or module script that must run before the first paint (theme, layout); else it runs too late.
4. Use `<link rel="expect">` with an element id, because head resources do not wait for the body. Name the end of the first screen for a fade and the named element for a morph; a morph without its target becomes an exit and an entry.
5. Preload an important image and give it dimensions and a placeholder color; `expect` waits for the parser, not for image data.
6. Use `media` on the expect link if widths show different content; each layout has its own first screen.
7. Block only on content of the first viewport, never on analytics, advertisements or third-party loaders; rendering waits for all blockers, and screen readers wait too.
8. Keep total blocking well under about 4 s; after that the browser skips the transition and `ready` rejects with `InvalidStateError`.
9. Make each `view-transition-name` unique in a page; a duplicate cancels the transition.
10. Set names in CSS. Use `pagereveal` only if the name depends on the previous page, in a render-blocking script, because a late listener misses the event. Clear the name after `finished`; a name that stays breaks later navigations and can keep the page out of the back/forward cache.

Example:
```html
<head>
  <title>Product</title>
  <link rel="stylesheet" href="/site.css">
  <link rel="preload" as="image" href="/hero.jpg" fetchpriority="high">
  <link rel="expect" href="#hero" blocking="render">
  <script async src="/theme.js" blocking="render"></script>
  <script>
    window.addEventListener('pagereveal', (event) => {
      const from = window.navigation?.activation?.from;
      if (!event.viewTransition || !from?.url) return;
      if (new URL(from.url).pathname !== '/products') return;
      const hero = document.querySelector('#hero');
      hero.style.viewTransitionName = 'hero';
      event.viewTransition.ready.catch((error) => {
        if (error.name !== 'InvalidStateError') console.error(error);
      });
      event.viewTransition.finished.finally(() => { hero.style.viewTransitionName = ''; });
    });
  </script>
</head>
```

Fallback: none is necessary. A browser without the feature does a usual navigation, and each browser with cross-document transitions also has the render-blocking features. The listener tests `event.viewTransition`.

Support: cross-document view transitions: limited, Chrome/Edge 126, Safari 18.2; not in Firefox. As of 2026-11.

See also: `ui-behaviors/cross-document-transitions`, `ui-behaviors/same-document-transitions`.

## ui-behaviors/cross-document-transitions

Use when: page loads of a multi-page site on 1 origin must have a fade or slide.

Rules:
1. Put the opt-in in a stylesheet that both pages load; 1 page alone does not animate.
2. Put it in the no-preference query; users who reduce motion get an instant navigation.
3. Replace the default cross-fade with animations on the old and new root pseudo-elements; that is the only CSS a fade or slide needs.
4. Set `types` in the at-rule for a page that always has 1 direction; no script is then necessary.
5. Compute a direction that depends on history in `pagereveal` from the activation entries, after a check that a transition and an activation exist; a first load has neither.
6. Select each animation with `:active-view-transition-type()` and change only `animation-name`; the timing stays in 1 place.

Example:
```html
<style>
  @keyframes leave { to { translate: -30px; opacity: 0; } }
  @keyframes arrive { from { translate: 30px; opacity: 0; } }
  @media (prefers-reduced-motion: no-preference) {
    @view-transition { navigation: auto; }
    ::view-transition-old(root) { animation: leave 0.4s both; }
    ::view-transition-new(root) { animation: arrive 0.4s both; }
    html:active-view-transition-type(back)::view-transition-old(root) { animation-name: arrive; animation-direction: reverse; }
    html:active-view-transition-type(back)::view-transition-new(root) { animation-name: leave; animation-direction: reverse; }
  }
</style>
<script>
  window.addEventListener('pagereveal', (event) => {
    const activation = window.navigation?.activation;
    if (!event.viewTransition || !activation?.from) return;
    if (activation.entry.index < activation.from.index) event.viewTransition.types.add('back');
  });
</script>
```

Fallback: a browser without it does an instant navigation. Test `'onpagereveal' in window` and `window.navigation?.activation`. If only the Navigation API is missing, get the type in another way or use a default type.

Support: same-document view transitions: newly available, Baseline 2025-10-14. Cross-document: limited, Chrome/Edge 126, Safari 18.2; not in Firefox. Navigation API: newly available, Baseline 2026-01-13 (Chrome/Edge 102, Firefox 147, Safari 26.2). As of 2026-11.

See also: `ui-behaviors/consistent-cross-document-transitions`, `ui-behaviors/directional-navigation-transitions`.

## ui-behaviors/custom-button-actions

Use when: a button must start an application-specific action on another element without a click listener for each button.

Rules:
1. Start each custom command with 2 hyphens; other names are kept for the browser.
2. Put in `commandfor` an id of the same document or the same shadow root; the browser looks in no other tree.
3. Listen on the target, because `command` does not bubble; for many targets use a capture listener on an ancestor.
4. Use the first item of `event.composedPath()` if the target can be in a shadow root; `event.target` is then the host.
5. Set states on `event.source`, because the browser adds none for a custom command: `aria-expanded` for a button that shows content, `aria-pressed` for a toggle, `aria-haspopup` with the role for a menu, listbox, tree, grid or dialog.
6. Use `aria-disabled="true"`, not `disabled`, on a button that its own action disables; `disabled` loses focus.
7. Reset the states of the other buttons in a reset action; else they show old values.

Example:
```html
<button type="button" commandfor="photo" command="--rotate">Rotate</button>
<button type="button" commandfor="photo" command="--outline" aria-pressed="false">Outline</button>
<img id="photo" src="harbor.jpg" alt="Harbor at dawn" width="400" height="300">
<script>
  const actions = {
    '--rotate': (target) => {
      const turns = Number(target.dataset.turns ?? 0) + 1;
      target.dataset.turns = String(turns);
      target.style.rotate = `${turns * 90}deg`;
    },
    '--outline': (target, source) => {
      source.setAttribute('aria-pressed', String(target.classList.toggle('outlined')));
    },
  };
  document.querySelector('#photo').addEventListener('command', (event) => {
    actions[event.command]?.(event.target, event.source);
  });
</script>
```

Fallback: test `'commandForElement' in HTMLButtonElement.prototype`. If missing, import `invokers-polyfill` on demand; it dispatches `command` and sets no ARIA state. Without a polyfill, define a small event class with `source` and `command` if `CommandEvent` does not exist. Add 1 delegated click listener that ignores a cancelled event, finds the button in the composed path, resolves the id in `button.getRootNode()` and dispatches the event on the target.

Support: invoker commands: newly available, Baseline 2025-12-12 (Chrome/Edge 135, Firefox 144, Safari 26.2). As of 2026-11.

See also: `ui-behaviors/declarative-dialog-popover-control`.

## ui-behaviors/declarative-dialog-popover-control

Use when: buttons must open and close a `<dialog>` or a popover without a script.

Rules:
1. Put the target id in `commandfor` and the action in `command`; the browser then does state, focus and `aria-expanded`.
2. Use `toggle-popover` for 1 button, or `show-popover` and `hide-popover` for 2; each button then has 1 clear action.
3. Give a popover target the `popover` attribute; the popover commands need it. Use `show-modal` and `close` for a modal dialog.
4. Do not put `popovertarget` and `commandfor` for the same popover on 1 button; it toggles 2 times.
5. Return the focus to the open button with a script when a hide button is inside a `popover="manual"` element; the browser returns the focus only for `auto` popovers.
6. Set `type="button"` on a command button in a form or with a `form` attribute; a submit button submits, and a button without a type does nothing.
7. Close with a close command or `<form method="dialog">`, not both; 2 close paths on 1 press conflict.

Example:
```html
<button type="button" commandfor="filters" command="toggle-popover">Filters</button>
<div id="filters" popover>Filter options</div>

<button type="button" commandfor="confirm" command="show-modal">Delete file</button>
<dialog id="confirm" aria-labelledby="confirm-title">
  <h2 id="confirm-title">Delete this file?</h2>
  <button type="button" commandfor="confirm" command="close">Cancel</button>
</dialog>
```

Fallback: if `commandForElement` is not in `HTMLButtonElement.prototype`, import `invokers-polyfill` on demand (package or module script); do not test `window` or `window.document`. The polyfill sets no ARIA state, so set it in a `command` listener on the target, because the event does not bubble. If `HTMLElement.prototype` has no `popover`, import `@oddbird/popover-polyfill`, use `setAttribute()` and not the property until it loads, match `:is(:popover-open, .\:popover-open)`, and hide closed popovers in `@supports not selector(:popover-open)`.

Support: invoker commands: newly available, Baseline 2025-12-12 (Chrome/Edge 135, Firefox 144, Safari 26.2). Popover: newly available, Baseline 2025-01-27. As of 2026-11.

See also: `ui-behaviors/custom-button-actions`, `ui-behaviors/light-dismiss-a-dialog`, `ui-behaviors/platform-controls-dismiss-dialog`.

## ui-behaviors/directional-navigation-transitions

Use when: a view of a single-page app must slide in from the side that agrees with forward or back.

Rules:
1. Get the direction from application logic and pass it in `types`; the browser does not know your view order.
2. Make 4 keyframe sets: out to left, in from right, out to right, in from left; forward uses the first 2 and back uses the last 2.
3. Animate `transform` (or `translate`, `scale`, `rotate`) and `opacity`; other properties can cause layout or paint.
4. Put shared timing on the root group (about 0.4 s) with an eased curve; a linear slide looks mechanical.
5. Turn the animation off for reduced motion; a full-view slide is strong movement.

Example:
```html
<style>
  @keyframes out-left { to { translate: -100%; opacity: 0; } }
  @keyframes in-right { from { translate: 100%; opacity: 0; } }
  @keyframes out-right { to { translate: 100%; opacity: 0; } }
  @keyframes in-left { from { translate: -100%; opacity: 0; } }
  ::view-transition-group(root) { animation-duration: 0.4s; animation-timing-function: ease-in-out; }
  @media (prefers-reduced-motion: no-preference) {
    html:active-view-transition-type(forward)::view-transition-old(root) { animation-name: out-left; }
    html:active-view-transition-type(forward)::view-transition-new(root) { animation-name: in-right; }
    html:active-view-transition-type(back)::view-transition-old(root) { animation-name: out-right; }
    html:active-view-transition-type(back)::view-transition-new(root) { animation-name: in-left; }
  }
  @media (prefers-reduced-motion: reduce) {
    ::view-transition-group(root), ::view-transition-old(root), ::view-transition-new(root) { animation: none; }
  }
</style>
<script>
  function changeView(update, direction) {
    if (!document.startViewTransition) return update();
    const typed = CSS.supports('selector(:active-view-transition-type(back))');
    return document.startViewTransition(typed ? { update, types: [direction] } : update);
  }
</script>
```

Fallback: if `document.startViewTransition` is missing, call the update function and return. A browser from before type support can have the method without the object form, so the example passes the plain function when the type selector is not supported; that gives the default cross-fade. Test this path in your oldest target browser.

Support: view transitions: newly available, Baseline 2025-10-14 (Chrome/Edge 111, Firefox 144, Safari 18). Active view transition types: newly available, Baseline 2026-01-13 (Chrome/Edge 125, Firefox 147, Safari 18.2). As of 2026-11.

See also: `ui-behaviors/same-document-transitions`, `ui-behaviors/cross-document-transitions`.

## ui-behaviors/drag-and-drop

Use when: the user must change the order of the items of 1 list or row. It does not cover a grid, a wrapped layout or a move between lists.

Rules:
1. Move the real children in the DOM, not with `order` or a reversed flex direction; reading and focus order must agree with the view.
2. Use a drag handle if items hold controls or text, and set `touch-action: none` and `user-select: none` on it only; the page and the rest of the item still scroll. Show the grabbing cursor with a class on the root, because the pointer leaves the handle.
3. Start on the primary button, capture the pointer, follow only that `pointerId` and end on `lostpointercapture` (not if a DOM move lost it and you captured again); other pointers must not interfere.
4. Find the target from layout midpoints (offset plus half size, corrected for client border and scroll) with the pointer clamped to the list; capture redirects `event.target`, and painted positions move. Drop before the first midpoint after the pointer, else at the end. In a right-to-left row reverse the comparison; its negative `scrollLeft` already fits the sum. Use `elementFromPoint()` only to select between containers.
5. Keep the source in its slot and show a marker in the gap, none if the drop changes nothing; shifted siblings disturb the target. Draw it with the 2 pseudo-elements of the list at fixed position, updated on target change and scroll. Do not use anchor positioning (it drifts in auto-scroll), and no transform, filter or contain on the list or its ancestors. Theme its color, size, opacity and shadow with custom properties, and use `Highlight` in forced colors.
6. Lift the real item with `translate`, z-index, scale 1.02, a shadow and `pointer-events: none`, plus the scroll change; a clone duplicates ids and loses state. Do not rotate it.
7. Move 1 time on release with `moveBefore()`, also for keyboard moves; it keeps focus, input values, media and capture. Escape cancels: record the rectangle, clear the offset, scroll the slot into view, animate back, announce.
8. Animate moves by first-last-invert-play on `translate` after you finish running animations, and skip it for reduced motion; an old animation must not clear the state of a new drag.
9. Auto-scroll in a frame loop: edge zones of item size up to a third of the list, speed by depth (limited) and frame time, target found again after each scroll; frame-rate differences must not change speed. No smooth scrolling. Leave about 1rem for ring and shadow, at the end as a margin of the last item.
10. Give a keyboard path: visible move buttons or an action menu (best), arrows on the handle, or pick up and drop with Space or Enter (`aria-pressed`, announcements, drop on blur); a drag can be impossible for a user. Arrows follow the list axis and visual direction, also right-to-left.
11. Announce item and position in a polite live region only if it changed, and announce a cancellation; noise hides the result.
12. After a move scroll the item to `nearest` before the animation, then focus with `preventScroll`; show the full item and its ring (`:has()`) on keyboard focus. Disable a move only if it has no target, and keep focus on the handle or the other move button.
13. If the order is user data, reordering must always work; else the default order without a script is sufficient.

Example:
```js
function moveItem(list, item, next) {
  if ('moveBefore' in Element.prototype) list.moveBefore(item, next);
  else list.insertBefore(item, next);
}
function dropTarget(list, item, clientY) {
  const box = list.getBoundingClientRect();
  const y = Math.min(Math.max(clientY, box.top), box.bottom) - box.top - list.clientTop + list.scrollTop;
  return [...list.children].find((el) => el !== item && el.offsetTop + el.offsetHeight / 2 > y) ?? null;
}
function wireHandle(list, item, handle) {
  handle.addEventListener('pointerdown', (event) => {
    if (event.isPrimary && event.button === 0) handle.setPointerCapture(event.pointerId);
  });
  handle.addEventListener('pointerup', (event) => {
    if (handle.hasPointerCapture(event.pointerId)) moveItem(list, item, dropTarget(list, item, event.clientY));
  });
}
```

Fallback: test `'moveBefore' in Element.prototype`, else insert the same node with `insertBefore()`, `before()` or `append()`. That loses capture and focus: listen on `window.document`, capture again after the move, focus the handle again, and delay the announcement about 500 ms with the old text cleared. Without `reading-flow`, focus follows DOM order, so order the DOM logically. Put `-webkit-user-select` before `user-select`. The example needs `position: relative` on the list.

Support: `moveBefore()`: limited, Chrome/Edge 133, Firefox 144; not in Safari. `reading-flow`: limited, Chrome/Edge 137. `user-select`: limited, Chrome 54, Edge 79, Firefox 69; Safari needs the prefix. As of 2026-11.

See also: `ui-behaviors/drag`, `ui-behaviors/move-dom-element-without-losing-state`.

## ui-behaviors/drag

Use when: the user must move a floating element (panel, toolbar, dialog) to a free position.

Rules:
1. Use a separate handle that is a native button, with a name that says what it moves and that Arrow keys work; a scripted dialog header alone has no role or name and can only be an extra drag area.
2. Put `cursor`, `touch-action` and `user-select` on the handle only; text and touch must work in the rest of the element.
3. Use a viewport position (`position: fixed`), and set `margin: 0` on a dialog or popover; the default margin shifts it.
4. Start only for button 0 and not on another control in the handle; store the offset from pointer to corner, so the element does not jump.
5. Capture the pointer and end on `lostpointercapture`; it covers every end. If a render can remove the handle, use document listeners, because capture is lost with it. Optionally wait for 4px of movement, so a click is not a drag.
6. Use 1 clamp function for pointer, keyboard and resize; a different limit for each loses the element off screen. For heavy layout, translate during the drag and write `left` and `top` on release; layout then runs 1 time.
7. Move by about 15px on Arrow keys and cancel the default; else the page scrolls.
8. Give a way without a drag (dock menu, target grid, buttons, track click); a drag can be impossible for a user. Add a help button that shows the keys.
9. Put a hidden polite live region in the page at load and announce a description ("docked left"), not coordinates; clear it after 1 s.

Example:
```js
const panel = document.querySelector('#panel');
const grip = document.querySelector('#panel-grip');
let offset = { x: 0, y: 0 };
function place(x, y) {
  panel.style.left = `${Math.max(0, Math.min(x, innerWidth - panel.offsetWidth))}px`;
  panel.style.top = `${Math.max(0, Math.min(y, innerHeight - panel.offsetHeight))}px`;
}
grip.addEventListener('pointerdown', (event) => {
  if (event.button !== 0) return;
  offset = { x: event.clientX - panel.offsetLeft, y: event.clientY - panel.offsetTop };
  grip.setPointerCapture(event.pointerId);
});
grip.addEventListener('pointermove', (event) => {
  if (grip.hasPointerCapture(event.pointerId)) place(event.clientX - offset.x, event.clientY - offset.y);
});
grip.addEventListener('keydown', (event) => {
  const step = { ArrowLeft: [-15, 0], ArrowRight: [15, 0], ArrowUp: [0, -15], ArrowDown: [0, 15] }[event.key];
  if (!step) return;
  event.preventDefault();
  place(panel.offsetLeft + step[0], panel.offsetTop + step[1]);
});
```

Fallback: dragging is an enhancement. Without JavaScript the element stays usable in a default position, and the handle stays hidden until the script starts. Write `-webkit-user-select` before `user-select` and test with `CSS.supports('user-select', 'none')`.

Support: `user-select`: limited, Chrome 54, Edge 79, Firefox 69; Safari needs the prefix. As of 2026-11.

See also: `ui-behaviors/drag-and-drop`, `ui-behaviors/declarative-dialog-popover-control`, `ui-behaviors/platform-controls-dismiss-dialog`.

## ui-behaviors/dynamic-sibling-animations

Use when: items of a list must animate one after the other with a small delay.

Rules:
1. Set the delay to `sibling-index()` times a step (for example 0.1 s); the index starts at 1 and follows DOM changes.
2. Use fill mode `both`; an item then keeps its first keyframe during the delay.
3. Set `animation: none` for reduced motion; a stagger is decoration.
4. Use a literal time in a support test, not `var()`; a value with `var()` always parses, so the test is always true.
5. Put the native rule in `@supports` when there is a fallback and the rule uses `var()`; without it an old browser accepts the rule, finds it invalid later and uses a delay of 0 s.

Example:
```html
<style>
  @keyframes rise { from { opacity: 0; translate: 0 12px; } }
  .stagger > li { --step: 0.1s; animation: rise 0.4s both; animation-delay: calc(var(--i, 1) * var(--step)); }
  @supports (animation-delay: calc(sibling-index() * 0.1s)) {
    .stagger > li { animation-delay: calc(sibling-index() * var(--step)); }
  }
  @media (prefers-reduced-motion: reduce) { .stagger > li { animation: none; } }
</style>
<ul class="stagger"><li>One</li><li>Two</li><li>Three</li></ul>
<script>
  if (!CSS.supports('animation-delay', 'calc(sibling-index() * 0.1s)')) {
    document.querySelectorAll('.stagger > li').forEach((item, i) => item.style.setProperty('--i', String(i + 1)));
  }
</script>
```

Fallback: test `animation-delay: calc(sibling-index() * 0.1s)` in `@supports` and `CSS.supports()`. For a dynamic list set the 1-based index by script, as in the example, and again for new items. For a small fixed list without a script, put `:nth-child()` delays in `@supports not (...)`; outside of it their higher specificity overrides the native rule.

Support: `sibling-index()` and `sibling-count()`: newly available, Baseline 2026-08-18 (Chrome/Edge 138, Firefox 154, Safari 26.2). As of 2026-11.

See also: `ui-behaviors/motion`, `ui-behaviors/parallax-scroll-effects`.

## ui-behaviors/dynamic-sort

Use when: a user action changes the order of a list, card grid or table.

Rules:
1. Move the nodes that exist; new nodes lose focus, inner scroll and images, and a transition cannot match them.
2. Move each node to the end in the new order in 1 pass; a minimum set of moves is not necessary. `moveBefore()` keeps iframe, animation and focus state.
3. Do not use `order` or a reversed flex direction; keyboard and screen reader order stay old.
4. In a table move rows in their body, not header rows and not into a new body; the table structure must stay.
5. Treat animation as optional: `match-element` gives each item a unique name. Try the list scope, then the document, then none; the list scope leaves the rest of the page usable.
6. Always set the final order in the update function; a new transition skips the old one.
7. Skip the transition over a few hundred items, because each becomes an image; virtualize over about 1000.
8. Announce 1 time (sort key, direction, count) in a status element that is already in the DOM; a live list is noise.
9. Keep focus on the control and let it show the order (`select`, radio, `aria-pressed`); the user stays oriented.
10. Do not read layout in the loop; it forces reflow. Use `content-visibility` with an intrinsic size for long lists and an Apply button for expensive orders.
11. Remove the animations of the 3 pseudo-elements for reduced motion; items fly across the list.

Example:
```html
<style>
  #results > li { view-transition-name: match-element; content-visibility: auto; contain-intrinsic-size: auto 3rem; }
  @media (prefers-reduced-motion: reduce) {
    ::view-transition-group(*), ::view-transition-old(*), ::view-transition-new(*) { animation: none; }
  }
</style>
<script>
  function sortList(list, nodes, status, message) {
    const canMove = 'moveBefore' in Element.prototype;
    const update = () => nodes.forEach((node) => (canMove ? list.moveBefore(node, null) : list.append(node)));
    const scope = nodes.length < 200 ? [list, document].find((item) => item.startViewTransition) : undefined;
    if (scope) scope.startViewTransition(update).ready.catch(() => {});
    else update();
    status.textContent = message;
  }
</script>
```

Fallback: test `'moveBefore' in Element.prototype`, else `append()`; inner state can be lost but the order is the same. Test `list.startViewTransition`, then `document.startViewTransition`, else update directly.

Support: view transitions: newly available, Baseline 2025-10-14. Element-scoped view transitions: limited, Chrome/Edge 147 (2026-04). `moveBefore()`: limited, Chrome/Edge 133, Firefox 144. As of 2026-11.

See also: `ui-behaviors/sortable-table`, `ui-behaviors/scoped-component-transitions`, `ui-behaviors/group-element-transitions`, `ui-behaviors/move-dom-element-without-losing-state`.

## ui-behaviors/group-element-transitions

Use when: cards or list items are added, removed or moved, and all must animate with the same rules.

Rules:
1. Give each item a unique `view-transition-name` and all items 1 `view-transition-class`; names match items and the class shares rules.
2. Set duration and easing 1 time on the group selector with the class (for example 0.5 s); 1 rule covers every item.
3. Select entry and exit with `:only-child`; a new item has only a new image and a removed item only an old image.
4. Ease out on entry and ease in on exit, with different durations if you want; this looks natural.
5. Set `pointer-events: none` on `::view-transition`; other elements stay usable.
6. Set `view-transition-name: none` on `:root`; a full-page image is not necessary and blocks input.
7. Remove the animation of groups, old and new images for reduced motion; items move far.

Example:
```html
<style>
  @keyframes slide-in { from { translate: 100vw; } }
  @keyframes slide-out { to { translate: 100vw; } }
  :root { view-transition-name: none; }
  .card { view-transition-class: card; }
  ::view-transition { pointer-events: none; }
  ::view-transition-group(.card) { animation-duration: 0.5s; }
  ::view-transition-new(.card):only-child { animation: slide-in 1s ease-out both; }
  ::view-transition-old(.card):only-child { animation: slide-out 0.5s ease-in both; }
  @media (prefers-reduced-motion: reduce) {
    ::view-transition-group(.card), ::view-transition-old(.card):only-child, ::view-transition-new(.card):only-child,
    ::view-transition-old(.card), ::view-transition-new(.card) { animation: none; }
  }
</style>
<ul id="cards"><li class="card" style="view-transition-name: card-1">First</li></ul>
<script>
  function change(update) {
    if (document.startViewTransition) document.startViewTransition(update);
    else update();
  }
</script>
```

Fallback: if `document.startViewTransition` is missing, call the update. A browser without the class ignores the class rules and still updates.

Support: view transitions and `view-transition-class`: newly available, Baseline 2025-10-14 (class: Chrome/Edge 125, Firefox 144, Safari 18.2). As of 2026-11.

See also: `ui-behaviors/dynamic-sort`, `ui-behaviors/same-document-transitions`, `ui-behaviors/scoped-component-transitions`.

## ui-behaviors/highlight-text-ranges

Use when: text ranges must get a style (search match, syntax color, spell mark) without a DOM change.

Rules:
1. Collect text nodes with a tree walker, not `innerHTML`, and keep the list until the content changes; the walk is expensive.
2. Set range limits on text nodes with character offsets; element offsets count child nodes.
3. Put all ranges with 1 style in 1 `Highlight`; 1 CSS rule then covers them.
4. Remove old highlights before you register new ones; old ranges stay otherwise. `CSS.highlights.clear()` removes every highlight of the page.
5. Set `priority` if highlights overlap; the larger value paints on top.
6. Use only `color`, `background-color`, `text-decoration`, `text-shadow` and the `-webkit-text-stroke` and `-webkit-text-fill` properties; layout and image properties have no effect.
7. Use `<mark>` when the mark has meaning; the accessibility tree has no highlight.
8. Keep text contrast at 4.5:1 (3:1 for large text: 18pt, or 14pt bold) and highlight against adjacent color at 3:1, or add an underline or shadow; color must not be the only signal.

Example:
```html
<style>
  ::highlight(search) { background-color: #ffe066; color: #000; text-decoration: underline; }
</style>
<script>
  function highlightMatches(root, term) {
    if (!CSS.highlights || !term) return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const ranges = [];
    while (walker.nextNode()) {
      const node = walker.currentNode;
      for (let at = node.data.indexOf(term); at !== -1; at = node.data.indexOf(term, at + term.length)) {
        const range = new Range();
        range.setStart(node, at);
        range.setEnd(node, at + term.length);
        ranges.push(range);
      }
    }
    CSS.highlights.clear();
    CSS.highlights.set('search', new Highlight(...ranges));
  }
</script>
```

Fallback: test `CSS.highlights`. Without it the text stays plain. If the mark is necessary, build a fragment for each text node from plain parts and `<mark>` elements, set their text with `textContent` (no HTML injection), and replace the node.

Support: custom highlights: newly available, Baseline 2026-03-24 (Chrome/Edge 105, Firefox 149, Safari 17.2). As of 2026-11.

See also: `ui-behaviors/search-hidden-content`.

## ui-behaviors/interactive-content-reveal

Use when: a soft spotlight follows the pointer and shows a decorative layer.

Rules:
1. Register the 2 size properties as `<length-percentage>`; a gradient stop can transition only if its property has a type. They must inherit, because the container changes them and the layer reads them.
2. Do not register or transition the position properties; the spot must follow the pointer at once.
3. Transition only the sizes (about 0.2 s) and set them on container hover; the spot then grows and shrinks softly. Remove the transition for reduced motion; the spot then goes on and off.
4. Give the layer `pointer-events: none`; clicks must go to the controls below.
5. Cache the rectangle and update it on resize and scroll, because reads on each move cost layout; set the position as a percentage of it.
6. Keep all content below visible, readable and keyboard reachable without the effect; many users never see the spot. Check 200% zoom, and 400% zoom without 2-axis scroll (start viewport 1280 by 1024); allow no more than 3 flashes in 1 s.

Example:
```html
<style>
  @property --inner { syntax: "<length-percentage>"; inherits: true; initial-value: 0px; }
  @property --outer { syntax: "<length-percentage>"; inherits: true; initial-value: 0px; }
  .box { position: relative; transition: --inner 0.2s, --outer 0.2s; }
  .box:hover { --inner: 100px; --outer: 120px; }
  .layer {
    position: absolute; inset: 0; pointer-events: none; background: gold;
    --spot: radial-gradient(circle at var(--x, 50%) var(--y, 50%), #000 var(--inner, 0px), transparent var(--outer, 0px));
    -webkit-mask-image: var(--spot); mask-image: var(--spot);
  }
  @media (prefers-reduced-motion: reduce) { .box { transition: none; } }
</style>
<div class="box"><p>Readable content</p><div class="layer" aria-hidden="true"></div></div>
<script>
  const box = document.querySelector('.box');
  let rect = box.getBoundingClientRect();
  const measure = () => { rect = box.getBoundingClientRect(); };
  new ResizeObserver(measure).observe(box);
  addEventListener('scroll', measure, { passive: true, capture: true });
  box.addEventListener('pointermove', (event) => {
    box.style.setProperty('--x', `${((event.clientX - rect.left) / rect.width) * 100}%`);
    box.style.setProperty('--y', `${((event.clientY - rect.top) / rect.height) * 100}%`);
  });
</script>
```

Fallback: give each `var()` a fallback value, because without `@property` there is no initial value; the spot then goes on and off without a transition. Test masks with `CSS.supports('mask-image', 'none')`, write `-webkit-mask-image` first for old browsers, and hide the layer if both are missing. The page must stay complete without a mask.

Support: registered custom properties: newly available, Baseline 2024-07-09 (Chrome/Edge 85, Firefox 128, Safari 16.4). Masks: widely available, Baseline 2023-12-07 (Chrome/Edge 120, Firefox 53, Safari 15.4). As of 2026-11.

See also: `ui-behaviors/motion`.

## ui-behaviors/interest-triggered-action-previews

Use when: hover or focus on a button or link must show a preview of its effect on another element.

Rules:
1. Put `interestfor` with the target id on a button or link; 1 source has 1 target, and 1 target can have many sources.
2. Apply the preview in `interest` on the target, remove it in `loseinterest`, and read the source from the event; 1 pair of listeners serves all sources.
3. Use it for secondary information only, also available in another way; some users do not get the preview.
4. Do not announce a preview in a live region; it starts on each pointer pass and becomes noise.
5. Set the delays in CSS (for example 0.2 s start, 0.1 s end), and 0 s start while a preview is active; a user who compares many sources must not wait.

Example:
```html
<style>
  [interestfor] {
    --interest-delay-start: 0.2s; --interest-delay-end: 0.1s;
    interest-delay-start: var(--interest-delay-start); interest-delay-end: var(--interest-delay-end);
  }
  .themes:has(:interest-source) [interestfor] { --interest-delay-start: 0s; }
  .themes:has(.interest-source) [interestfor] { --interest-delay-start: 0s; }
  #page[data-preview="dark"] { background: #222; color: #fff; }
  #page[data-preview="light"] { background: #fff; color: #222; }
</style>
<div class="themes">
  <button type="button" interestfor="page" data-theme="dark">Use dark theme</button>
  <button type="button" interestfor="page" data-theme="light">Use light theme</button>
</div>
<div id="page">Page text</div>
<script>
  const page = document.querySelector('#page');
  page.addEventListener('interest', (event) => { page.dataset.preview = event.source.dataset.theme; });
  page.addEventListener('loseinterest', () => { delete page.dataset.preview; });
</script>
```

Fallback: test `'interestForElement' in HTMLButtonElement.prototype` and load the `interestfor` polyfill package only if it is missing, preferably in the bundle. The polyfill uses the classes `.interest-source` and `.interest-target`; match them with `:is()` or in a second rule. It reads delays from `--interest-delay-start` and `--interest-delay-end`, so set these and refer to them from the real properties.

Support: interest invokers: limited, Chrome/Edge 149 (2026-06); not in Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/interest-triggered-tooltips`, `ui-behaviors/custom-button-actions`.

## ui-behaviors/interest-triggered-tooltips

Use when: hover or focus must show short extra information, or a small "i" or "?" button must show longer help.

Rules:
1. Select by importance: a tooltip for a clarification that a user can miss, a help button (toggletip) for what some users want, inline text for what most need; hidden help is often not found.
2. Give the tip `popover="hint"` and an id; a hint closes other hints but not auto or manual popovers, and has light dismiss. Put `interestfor` on a button or link that looks like it has more information.
3. Set ARIA by case, so nothing is read 2 times. Text equal to the trigger name: none. Trigger without a name: `aria-labelledby` to the tip. Trigger that also opens the tip on press: `role="tooltip"`, `aria-expanded` on the trigger, tip directly after it. Trigger with another action: `role="tooltip"` and `aria-describedby`, never `aria-expanded`.
4. Do not put a press-open tip on a control that uses `aria-expanded` for another thing; 1 state cannot say 2 things.
5. Do not move focus on interest (WCAG 3.2.1), and add no `aria-haspopup` or live region; a tip is neither menu nor alert.
6. Set the ARIA by 1 repeatable script at DOM ready, before the polyfill; wiring on focus misses browse-mode users. Compare normalized text with the name (labelledby, label, text with image alt, title) and never replace author ARIA. A hidden popover is a correct label or description target.
7. Keep `aria-expanded` in step with 1 capture `toggle` listener on the document, because `toggle` does not bubble; interest events miss other ways to open.
8. Keep WCAG 1.4.13: Escape closes it, the pointer can move onto it, it stays until interest ends.
9. Set `position-area`, a flip fallback, `inset: auto` and `margin: 0`; the trigger is the implicit anchor, so `anchor-name` is not necessary.
10. Give a help button `interestfor`, `popovertarget`, `popovertargetaction="show"` (a toggle closes what hover opened) and a name that says what it shows. Keep `hint`, because `auto` closes an open menu.

Example:
```html
<style>
  @supports (position-area: block-start) {
    [popover="hint"] { position-area: block-start; position-try-fallbacks: flip-block; inset: auto; margin: 0; }
  }
</style>
<button type="button" interestfor="save-tip" aria-describedby="save-tip">Save</button>
<div id="save-tip" popover="hint" role="tooltip">Saves a draft. Nothing is published.</div>
<button type="button" aria-label="Help: file limits" aria-expanded="false" interestfor="limit-tip" popovertarget="limit-tip" popovertargetaction="show">?</button>
<div id="limit-tip" popover="hint" role="tooltip">A file can have 10 MB.</div>
<script>
  document.addEventListener('toggle', (event) => {
    if (!event.target.id) return;
    const selector = `[aria-expanded][interestfor="${CSS.escape(event.target.id)}"]`;
    document.querySelectorAll(selector).forEach((el) => el.setAttribute('aria-expanded', String(event.newState === 'open')));
  }, true);
</script>
```

Fallback: test `'interestForElement' in HTMLButtonElement.prototype`; if missing load the `interestfor` polyfill, match `.interest-source` and `.interest-target` with `:is()`, and set `--interest-delay-start` and `--interest-delay-end`. If `popover` is not in `HTMLElement.prototype`, load `@oddbird/popover-polyfill` and match `.\:popover-open`. Probe hint: set the `popover` property to `hint` and read it back; another value means the tip acts as manual. For tips with a `popovertarget` trigger, then set `auto` in a capture `beforetoggle` listener with new state `open` (a change after open closes it). Test `CSS.supports('anchor-name: --a')`; either load `@oddbird/css-anchor-positioning` (it needs explicit names, `anchor()` insets in place of `position-area`, and rules outside `@supports`) or keep the example's `@supports`, which leaves a centered popover or your fixed bottom bar.

Support: interest invokers: limited, Chrome/Edge 149. `popover="hint"`: limited, Chrome/Edge 151, Firefox 153 (2026-07); not in Safari. Popover: newly available, Baseline 2025-01-27. Anchor positioning as a full set: limited, Chrome/Edge 157 (2026-11), Safari 27 (2026-09); not in Firefox. As of 2026-11.

See also: `ui-behaviors/interest-triggered-action-previews`, `ui-behaviors/declarative-dialog-popover-control`.

## ui-behaviors/light-dismiss-a-dialog

Use when: a click or tap outside a modal dialog must close it.

Rules:
1. Set `closedby="any"`; it permits outside click, close request and script. `closerequest` (the modal default) permits close request and script, and `none` only script.
2. Open with `showModal()`; a modal has the backdrop and inert page that outside dismissal needs. The attribute also applies to a non-modal dialog, but this guide does not cover that case, so test it.
3. Show a close button always and give the dialog a name; not every user can click outside or know what opened.
4. Listen for `cancel` or `close` for logic before or after close, not for `click`; a click misses Escape and other close requests.
5. Let a menu or combobox in the dialog take the Escape key itself; else the dialog closes by accident.
6. Style the backdrop; the user must see the modal state.

Example:
```html
<style>dialog::backdrop { background-color: rgb(0 0 0 / 0.5); }</style>
<button type="button" id="open-share">Share</button>
<dialog id="share" closedby="any" aria-labelledby="share-title">
  <h2 id="share-title">Share</h2>
  <form method="dialog"><button>Close</button></form>
</dialog>
<script>
  const dialog = document.querySelector('#share');
  document.querySelector('#open-share').addEventListener('click', () => dialog.showModal());
  if (!('closedBy' in HTMLDialogElement.prototype)) {
    dialog.addEventListener('click', (event) => {
      if (event.target !== dialog) return;
      const box = dialog.getBoundingClientRect();
      const insideX = event.clientX >= box.left && event.clientX <= box.right;
      const insideY = event.clientY >= box.top && event.clientY <= box.bottom;
      if (!insideX || !insideY) dialog.close();
    });
  }
</script>
```

Fallback: test `'closedBy' in HTMLDialogElement.prototype`. Else use the click listener of the example. It compares the pointer with the dialog rectangle, because a click on the padding also has the dialog as target.

Support: `closedby`: limited, Chrome/Edge 134, Firefox 141; not in Safari. As of 2026-11.

See also: `ui-behaviors/platform-controls-dismiss-dialog`, `ui-behaviors/prevent-page-scroll-under-modal-dialog`, `ui-behaviors/declarative-dialog-popover-control`.

## ui-behaviors/motion

Use when: you add an animation of any kind and must select the technique, the cost and the accessible form.

Rules:
1. Draw the focus ring on a parent of a clipped or masked element; a clip or mask also cuts the outline.
2. Use a scroll timeline, not a listener, for decoration that follows scroll, and a view transition for a change of layout state; both avoid script work for each frame.
3. Animate opacity and transforms, so the work stays on the compositor; use `@starting-style` with discrete transitions for entry and exit.
4. Give a visible pause control with keyboard operation to motion that starts by itself, lasts over 5 s and is next to other content (WCAG 2.2.2); reduced motion does not replace it. If its label changes between Pause and Play, do not also set `aria-pressed`.
5. Let nothing flash more than 3 times in 1 s, for any preference (WCAG 2.3.1).
6. Make the element reach its final state without animation; it must not stay hidden, and focus marks must show.
7. Put the animation in the no-preference query if reduced means none, or override parameters in the reduce query if it means gentler; the query states the intent.
8. Do not set a global near-zero duration, because it makes some motion more abrupt; decide for each case in a nested query and keep color transitions.
9. Use `event.animation`; a search in `getAnimations()` by name fails for script animations, equal names and pseudo-elements.
10. Continue at once if `getAnimations()` is empty; an end event does not fire for an animation that never runs.

Example:
```html
<style>
  @keyframes spin { to { rotate: 1turn; } }
  @keyframes sweep { to { translate: 100%; } }
  .spinner { @media (prefers-reduced-motion: no-preference) { animation: spin 1s linear infinite; } }
  .progress { animation: sweep 1s linear infinite; @media (prefers-reduced-motion: reduce) { animation-duration: 20s; } }
</style>
<script>
  document.addEventListener('animationend', (event) => {
    const animation = event.animation
      ?? event.target.getAnimations().find((item) => item.animationName === event.animationName);
    if (animation?.effect.pseudoElement) return;
    event.target.classList.add('animation-done');
  });
</script>
```

Fallback: test `'animation' in AnimationEvent.prototype` (or `TransitionEvent.prototype`), else filter `event.target.getAnimations()` by `animationName` or `transitionProperty`. That search finds an ended animation only if its fill keeps it in effect.

Support: no Baseline date is known for this guide as a whole. Verify each feature. As of 2026-11.

See also: `ui-behaviors/animate-element-entry-exit`, `ui-behaviors/animate-to-from-top-layer`, `ui-behaviors/physics-based-easing`, `ui-behaviors/same-document-transitions`.

## ui-behaviors/move-dom-element-without-losing-state

Use when: an element must get a new parent or position without an iframe reload, animation restart or focus loss.

Rules:
1. Call `moveBefore()` with 2 arguments, where a null reference moves to the end; it is 1 atomic move, while the old methods remove and insert.
2. Define `connectedMoveCallback()` on a custom element that moves; only then do `connectedCallback()` and `disconnectedCallback()` not run for the move.
3. Do not let focus go to the body; a keyboard user loses their place.
4. Move as a result of a user action if possible; an unexpected move confuses.
5. Keep a DOM order that makes sense when read in sequence; the move changes reading and focus order.
6. Confirm the move in a live region if the user must know of it; a screen reader does not announce a move.

Example:
```html
<div id="sidebar"><iframe id="player" src="/player.html" title="Video player"></iframe></div>
<div id="main"></div>
<button type="button" id="enlarge">Enlarge player</button>
<p role="status" id="move-status"></p>
<script>
  document.querySelector('#enlarge').addEventListener('click', () => {
    const parent = document.querySelector('#main');
    const player = document.querySelector('#player');
    if ('moveBefore' in Element.prototype) parent.moveBefore(player, null);
    else parent.insertBefore(player, null);
    document.querySelector('#move-status').textContent = 'Player moved to the main area.';
  });
</script>
```

Fallback: test `'moveBefore' in Element.prototype`, else `insertBefore()`. The state is then lost.

Support: `moveBefore()`: limited, Chrome/Edge 133, Firefox 144; not in Safari. As of 2026-11.

See also: `ui-behaviors/persistent-top-layer-ui`, `ui-behaviors/dynamic-sort`, `ui-behaviors/drag-and-drop`.

## ui-behaviors/parallax-scroll-effects

Use when: layers must move at different speeds while the page scrolls.

Rules:
1. Clip the overflow of the wrapper and give it the height of 1 layer (for example 100vh); the wrapper is not the scroller.
2. Name a view timeline on the wrapper, and give each layer that timeline with a linear animation and fill mode `both`; all layers then follow 1 scroll position.
3. Use different keyframe distances for a fixed set of layers with 1 range; this is the simplest. Use different ranges (same start `entry 25%`, an end that grows with index divided by count) when layers end at different scroll points.
4. Hardcode values for few layers, or use `sibling-index()` and `sibling-count()` for many; then no rule is necessary for each layer.
5. Put `animation-timeline` and `animation-range` after the shorthand, which resets them.
6. Animate transform and opacity only, and remove the animation for reduced motion; parallax can cause sickness.

Example:
```html
<style>
  @keyframes drift { from { transform: translateY(calc(100px * var(--depth))); } }
  .scene { block-size: 100vh; overflow: clip; position: relative; view-timeline: --scene; }
  .layer { position: absolute; inset: 0; }
  .layer:nth-child(1) { --depth: 1; }
  .layer:nth-child(2) { --depth: 2; }
  @supports (animation-timeline: view()) and (animation-range: entry) {
    .layer { animation: drift linear both; animation-timeline: --scene; animation-range: entry 25% exit 100%; }
  }
  @media (prefers-reduced-motion: reduce) { .layer { animation: none; } }
</style>
<div class="scene">
  <div class="layer">Hills</div>
  <div class="layer">Trees</div>
</div>
```

Fallback: test `(animation-timeline: view()) and (animation-range: entry)`; the second part excludes partial support. Decoration needs no fallback, and the `scroll-timeline-polyfill` package is not complete, so do not use it. If necessary, check `matchMedia('(prefers-reduced-motion: reduce)')` first, because a media query does not stop inline styles. An `IntersectionObserver` then adds a scroll listener only while the wrapper is visible. The listener computes progress from wrapper position, wrapper height and window height, sets each layer to its first offset times the rest of the progress, and runs 1 time at the start. An array index starts at 0 and the CSS index at 1, so add 1.

Support: scroll-driven animations: newly available, Baseline 2026-10-27 (Chrome/Edge 115, Firefox 159, Safari 26). Sibling functions: newly available, Baseline 2026-08-18. As of 2026-11.

See also: `ui-behaviors/scroll-entry-exit-effects`, `ui-behaviors/scrollytelling`, `ui-behaviors/dynamic-sibling-animations`.

## ui-behaviors/persistent-top-layer-ui

Use when: an open dialog, popover or fullscreen element must get a new parent and stay open.

Rules:
1. Use `moveBefore(node, null)`; old methods remove the node, and removal closes it.
2. Test support before the call; the method does not exist in every browser.
3. In the fallback store which open state the node had before the move; a guess by element kind opens a non-modal dialog or a popover as a modal.

Example:
```js
function reparent(node, parent) {
  if ('moveBefore' in Element.prototype) {
    parent.moveBefore(node, null);
    return;
  }
  const isOn = (selector) => CSS.supports(`selector(${selector})`) && node.matches(selector);
  const wasModal = isOn(':modal') && node.hasAttribute('open');
  const wasPopover = isOn(':popover-open');
  parent.insertBefore(node, null);
  if (wasModal) {
    node.removeAttribute('open');
    node.showModal();
  } else if (wasPopover) {
    node.showPopover();
  }
}
```

Fallback: without `'moveBefore' in Element.prototype` the example inserts the node and opens it again. `showModal()` needs the old `open` attribute removed first. `matches(':popover-open')` throws in a browser that does not know the selector, so test the selector first. Fullscreen ends and cannot come back without a user action.

Support: `moveBefore()`: limited, Chrome/Edge 133, Firefox 144; not in Safari. As of 2026-11.

See also: `ui-behaviors/move-dom-element-without-losing-state`, `ui-behaviors/animate-to-from-top-layer`.

## ui-behaviors/physics-based-easing

Use when: a transition must look like a spring or a bounce.

Rules:
1. Make the stops with a tool from a function or path and keep them in a custom property; many manual stops are not practical.
2. Remove the stops that do not change the look; the browser draws straight lines between stops, so more stops are smoother but larger. A stop is an output value with an optional input percentage.
3. Let a spring go over 1 and come back several times; let a bounce reach 1, fall below it and return, with smaller falls. These shapes make the effect readable.
4. Always set a duration and tune it (for example spring 0.8 s, bounce 0.4 s); the function has none.
5. Use it on transform (or `scale`, `translate`, `rotate`); opacity flickers when the value goes outside 0 to 1.
6. Remove it for reduced motion; an overshoot is extra movement.

Example:
```css
.badge { transition: scale 0.4s cubic-bezier(0.34, 1.56, 0.64, 1); }
.badge:hover { scale: 1.2; }
@supports (animation-timing-function: linear(0, 1)) {
  .badge {
    --spring: linear(0, 0.801, 1.222, 1.148, 0.992, 0.952, 0.983, 1.008, 1.008, 1, 1);
    transition: scale 0.8s var(--spring);
  }
}
@media (prefers-reduced-motion: reduce) { .badge { transition: none; } }
```

Fallback: give a usual easing first, then the `linear()` easing in `@supports (animation-timing-function: linear(0, 1))`. Without `@supports` this works only with a literal `linear()` in `transition-timing-function`; a declaration with `var()` always parses. If the effect is necessary in old browsers, load a JS library (Motion or GSAP) only when `CSS.supports('animation-timing-function', 'linear(0, 1)')` is false.

Support: `linear()`: widely available, Baseline 2023-12-11 (Chrome/Edge 113, Firefox 112, Safari 17.2). As of 2026-11.

See also: `ui-behaviors/motion`.

## ui-behaviors/platform-controls-dismiss-dialog

Use when: a modal dialog must close with Escape, the mobile back control or an assistive gesture.

Rules:
1. Open with `showModal()` or the `show-modal` command; a modal dialog accepts close requests by default.
2. Do not write `closedby="closerequest"` on a modal, because it is the default; use `any` to add outside click.
3. Show a close button always, with a name if it has only an icon; not every user knows the platform control.
4. Let a menu or combobox in the dialog take the Escape key itself; else the dialog closes by accident.
5. Give the dialog a name; a screen reader announces it on open.

Example:
```html
<button type="button" commandfor="terms" command="show-modal">Read the terms</button>
<dialog id="terms" aria-labelledby="terms-title">
  <h2 id="terms-title">Terms</h2>
  <p>You can cancel at any time.</p>
  <button type="button" commandfor="terms" command="close" aria-label="Close">
    <span aria-hidden="true">×</span>
  </button>
</dialog>
```

Fallback: none for close requests. Escape works in all browsers with modal dialogs, and there is no good script for the mobile back control. If `commandForElement` is not in `HTMLButtonElement.prototype`, open with `showModal()` and close with `close()` from click listeners.

Support: `closedby`: limited, Chrome/Edge 134, Firefox 141; not in Safari. As of 2026-11.

See also: `ui-behaviors/light-dismiss-a-dialog`, `ui-behaviors/declarative-dialog-popover-control`.

## ui-behaviors/prevent-page-scroll-under-modal-dialog

Use when: the page must not scroll below an open modal dialog.

Rules:
1. Set `overscroll-behavior: contain` (or `none`) on `dialog:modal`; a dialog is a scroll container by default, so scroll at its end stays in it.
2. Set `overflow: hidden` and `overscroll-behavior: contain` on `dialog::backdrop`; the default `visible` is not a scroll container, and the second property then has no effect.
3. Do not use `overflow: clip` or `visible` on the 2 elements; neither makes a scroll container.
4. Do not lock the root with hidden overflow or fixed position; it removes the scrollbar, moves the layout, can lose the scroll position and can break sticky elements.

Example:
```css
dialog:modal { overscroll-behavior: contain; }
dialog::backdrop { overflow: hidden; overscroll-behavior: contain; }
```

Fallback: no test exists. `@supports (overscroll-behavior: contain)` is true in all modern browsers, also where the property works only with overflow. Use it as an enhancement: an older browser still contains scroll when the dialog has overflow, and the modal still makes the page inert.

Support: `overscroll-behavior` on containers without overflow: limited, Chrome/Edge 144 (2026-01), Firefox 150 (2026-04); not in Safari. As of 2026-11.

See also: `ui-behaviors/light-dismiss-a-dialog`, `ui-behaviors/platform-controls-dismiss-dialog`.

## ui-behaviors/same-document-transitions

Use when: 2 views of a single-page app share an element (list thumbnail and detail image), and it must morph from one to the other.

Rules:
1. Make the DOM change in the callback; the browser takes an image before and after it.
2. Use a name at most 1 time in each state (any name but `none`, `auto` and `match-element`); 2 elements with 1 name cancel the animation, though the DOM still changes. Use several names for several pairs.
3. For a list select 1 way. Way A: each item has a unique name and the detail element gets that name. Way B: the detail element has a fixed name, and only the selected item gets it by a class before the start. Way B has less CSS and more cleanup.
4. Remove a temporary name after `finished`; the next transition fails otherwise.
5. Set `width: fit-content` on text in both views, because it stretches otherwise. For a changed aspect ratio give the old and new images full height and use `object-fit` and `object-position`.
6. Use it for the main content only, without elements that run an animation; their image stands still.
7. Move focus to the heading of the new view (`tabindex="-1"`) after the change, also without support; a transition does not move focus.
8. Remove all 3 pseudo-element animations for reduced motion; a morph moves across the screen.

Example:
```html
<style>
  #detail img, .thumb.selected { view-transition-name: photo; }
  ::view-transition-old(photo), ::view-transition-new(photo) { height: 100%; object-fit: cover; }
  @media (prefers-reduced-motion: reduce) {
    ::view-transition-group(*), ::view-transition-old(*), ::view-transition-new(*) { animation: none; }
  }
</style>
<script>
  function swapView(thumb, update, heading) {
    thumb.classList.add('selected');
    const finish = () => {
      thumb.classList.remove('selected');
      heading.focus();
    };
    if (document.startViewTransition) {
      document.startViewTransition(update).finished.finally(finish);
    } else {
      update();
      finish();
    }
  }
</script>
```

Fallback: if `document.startViewTransition` is missing, update the DOM, move the focus and return. The example works for forward and back if `update` sets `hidden` on the view that leaves and the heading has `tabindex="-1"`.

Support: view transitions: newly available, Baseline 2025-10-14 (Chrome/Edge 111, Firefox 144, Safari 18). As of 2026-11.

See also: `ui-behaviors/group-element-transitions`, `ui-behaviors/scoped-component-transitions`, `ui-behaviors/directional-navigation-transitions`, `ui-behaviors/cross-document-transitions`.

## ui-behaviors/scoped-component-transitions

Use when: 1 component must run a view transition while the rest of the page stays usable, or several components must run at the same time.

Rules:
1. Call `startViewTransition()` on the component root, the scope; only its subtree is captured. A document transition covers fixed headers and popovers, blocks the pointer and stops other transitions.
2. Name the children, unique in the scope only. Move nodes and do not make new ones, because `match-element` needs the same nodes.
3. Expect the scope to take part with the name `root`: its size change animates and its overflow clips the images. Do not set its name to `none` if it clips or changes size.
4. Give a captured child that clips its own captured children `view-transition-group: contain`, a class, and `overflow: clip` on `::view-transition-group-children(.class)`; else the children paint outside.
5. Set `view-transition-scope: all` on repeated or nested components; the browser adds it only while a scope runs, and an outer transition could capture the inner names.
6. Name a wrapper if an outer transition must move a component that runs, or let the outer one capture the children and copy the clip as in rule 4; the inner names are not visible outside.
7. Catch the rejection of `ready`; a second call on the same element skips the first one.
8. Use the smallest scope that changes: the list for a reorder, the card if its height changes also; less is frozen.
9. Focus a neighbor in the callback if you remove the focused element; focus goes to the body otherwise.
10. Remove all 3 pseudo-element animations for reduced motion; items move across the component.

Example:
```html
<style>
  .board { view-transition-scope: all; }
  .board > li { view-transition-name: match-element; }
  .board::view-transition-group(*) { animation-duration: 300ms; }
  @media (prefers-reduced-motion: reduce) {
    .board::view-transition-group(*), .board::view-transition-old(*), .board::view-transition-new(*) { animation: none; }
  }
</style>
<script>
  function scoped(scope, update) {
    if (!('startViewTransition' in Element.prototype)) return update();
    const transition = scope.startViewTransition(update);
    transition.ready.catch(() => {});
    return transition;
  }
  function reorder(board, ids, nodes) {
    scoped(board, () => ids.forEach((id) => board.append(nodes.get(id))));
  }
</script>
```

Fallback: test `'startViewTransition' in Element.prototype`, not the document method. Without it update directly. A document transition as fallback is possible but not recommended: it has the problems of rule 1 and needs the clip rules.

Support: element-scoped view transitions: limited, Chrome/Edge 147 (2026-04); not in Firefox, Safari. Document view transitions: newly available, Baseline 2025-10-14. As of 2026-11.

See also: `ui-behaviors/dynamic-sort`, `ui-behaviors/group-element-transitions`, `ui-behaviors/same-document-transitions`.

## ui-behaviors/scroll-completion-effects

Use when: a highlight, focus move or animation must wait until a script scroll ends.

Rules:
1. Await the return value of the scroll call, then run the effect; the promise resolves at once if no scroll is necessary.
2. Do not guess with a timer or use `scrollend` alone; a timer is too early or too late, and `scrollend` does not fire if nothing scrolls.
3. Keep a counter and stop after the await if it changed; a new scroll on the container resolves the old promise and does not reject it.
4. Use a link for a trigger that moves the user to another place, and send focus there; the role then agrees with the result. Focus with `preventScroll`; the browser scrolls again otherwise.
5. Give important information also as text with contrast and in a live region; a visual effect is easy to miss.
6. Check a root scroll in Chrome: a defect is reported where the `scrollIntoView()` promise resolves too early; nested scrollers are correct. Do not add a scroller only to avoid this.

Example:
```js
let turn = 0;
function settled(scroller, result) {
  if (result instanceof Promise) return result;
  return new Promise((resolve) => {
    let timer = 0;
    const done = () => {
      clearTimeout(timer);
      ['scroll', 'scrollend'].forEach((type) => scroller.removeEventListener(type, type === 'scroll' ? wait : done));
      resolve();
    };
    const wait = () => { clearTimeout(timer); timer = setTimeout(done, 100); };
    scroller.addEventListener('scroll', wait, { passive: true });
    scroller.addEventListener('scrollend', done);
    wait();
  });
}
async function goTo(scroller, target) {
  const mine = ++turn;
  const behavior = matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth';
  await settled(scroller, target.scrollIntoView({ behavior, block: 'center' }));
  if (mine !== turn) return;
  target.focus({ preventScroll: true });
  target.classList.add('arrived');
}
```

Fallback: an old browser returns `undefined`, so a plain `await` continues at once; this is sufficient for decoration. If the wait is necessary, test `instanceof Promise` as in the example. Pass `window.document` as the scroller for a root scroll, and give the target `tabindex="-1"`.

Support: scroll method promises: limited, Chrome/Edge 150 (2026-06 and 2026-07); not in Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/scroll-target-on-load`, `ui-behaviors/same-document-transitions`.

## ui-behaviors/scroll-entry-exit-effects

Use when: an element must animate when it comes into and goes out of the scroll area.

Rules:
1. Use 2 animations on 1 element, entry with fill `backwards` and exit with fill `forwards`, and list the ranges in the same order; the fills keep the 2 from a conflict.
2. Or use 1 keyframe set with `entry 0%`, `entry 100%`, `exit 0%` and `exit 100%`, fill `both` and no range property; it keeps the logic together. Set the resting value at `entry 100%` and `exit 0%`, or it drifts between the ends. 2 sets are easier to reuse.
3. Use `view()` when the element tracks itself and a named timeline (2 hyphens) to share it. Add `timeline-scope` on a common ancestor if the owner is not an ancestor; the name is not visible otherwise.
4. Say `inline` for a horizontal scroller; the default axis is block.
5. Put timeline and range after the shorthand, which resets them.
6. Animate transforms and opacity, all in the no-preference query; this stays smooth and respects the user.

Example:
```css
@media (prefers-reduced-motion: no-preference) {
  @supports (animation-timeline: view()) and (animation-range: entry) {
    @keyframes grow { from { scale: 0.5; } }
    @keyframes shrink { to { scale: 0.5; } }
    .feed > li {
      animation: grow linear backwards, shrink linear forwards;
      animation-timeline: view();
      animation-range: entry, exit;
    }
  }
}
```

Fallback: test `(animation-timeline: view()) and (animation-range: entry)`; the second part excludes partial support. Decoration needs no fallback, and the `scroll-timeline-polyfill` package is not complete, so do not use it. Else, if `matchMedia('(prefers-reduced-motion: reduce)')` does not match, use an `IntersectionObserver` with 101 thresholds from 0 to 1 and set the scale to 0.5 plus half of `intersectionRatio`.

Support: scroll-driven animations: newly available, Baseline 2026-10-27 (Chrome/Edge 115, Firefox 159, Safari 26). As of 2026-11.

See also: `ui-behaviors/parallax-scroll-effects`, `ui-behaviors/scrollytelling`.

## ui-behaviors/scroll-snap-realtime-feedback

Use when: thumbnails or dots must show the next snap item during a scroll gesture.

Rules:
1. Set only a light pending class in `scrollsnapchanging`; it fires often.
2. In `scrollsnapchange` remove pending, set active and set `aria-current`; assistive technology must get the final item only.
3. Use `snapTargetInline` for horizontal and `snapTargetBlock` for vertical scroll, and stop if the target is not in the list; the other axis can be null.
4. Set the first state after load, because a restored scroll position starts no event. Take the item with the smallest distance from its center to the container center (for start alignment compare offset and scroll). The container must be the offset parent.
5. Use a labelled section, a control group with `focusgroup="toolbar wrap"`, control names that agree with item names, and a focusable scroller with role and name; each part is then reachable and understood.
6. Do not use it for a 1-slide carousel that moves by itself; that needs more controls.

Example:
```js
const scroller = document.querySelector('#photos');
const dots = [...document.querySelectorAll('#photo-dots button')];
const items = [...scroller.children];
function mark(target, name) {
  const index = items.indexOf(target);
  if (index < 0) return;
  dots.forEach((dot, i) => {
    dot.classList.remove('pending');
    dot.classList.toggle(name, i === index);
    if (name !== 'active') return;
    if (i === index) dot.setAttribute('aria-current', 'true');
    else dot.removeAttribute('aria-current');
  });
}
function markNearest() {
  const middle = scroller.scrollLeft + scroller.clientWidth / 2;
  const distance = (item) => Math.abs(item.offsetLeft + item.offsetWidth / 2 - middle);
  mark(items.reduce((best, item) => (distance(item) < distance(best) ? item : best)), 'active');
}
scroller.addEventListener('scrollsnapchanging', (event) => mark(event.snapTargetInline, 'pending'));
scroller.addEventListener('scrollsnapchange', (event) => mark(event.snapTargetInline, 'active'));
if (document.readyState === 'complete') markNearest();
else addEventListener('load', markNearest);
```

Fallback: required, because the controls are wrong otherwise. Test `'onscrollsnapchanging' in HTMLElement.prototype`. Else on `scroll` (passive) do 1 nearest check for each frame and set pending, and make it active on `scrollend` or after 100 ms without scroll. Test `'focusGroup' in HTMLElement.prototype`; if missing, set `role="toolbar"` and a roving tabindex with left and right Arrow keys that wrap, only on enabled buttons of that group.

Support: scroll snap events: limited, Chrome/Edge 129; not in Firefox, Safari. Scroll snap: widely available, Baseline 2020-01-15. `focusgroup`: limited, Chrome/Edge 150. As of 2026-11.

See also: `ui-behaviors/scroll-snap-state-sync`, `ui-behaviors/carousel-snap-highlights`, `ui-behaviors/swipe-to-reveal`.

## ui-behaviors/scroll-snap-state-sync

Use when: a table of contents or side list must mark the section where the scroll stopped.

Rules:
1. Set snap on the scroller and the alignment on the section headings; the event does not fire without snap targets.
2. On `scrollsnapchange` set `aria-current` on the link with the id of the target and remove it from others; only 1 link is current.
3. Put the links in a labelled navigation; the event gives no state to assistive technology.
4. Use `proximity` for articles; `mandatory` can make text between 2 targets unreachable if it is longer than the screen.
5. Give the target heading `tabindex="-1"`; keyboard focus then goes with the link.
6. Make the scroller focusable with a name and a role (a `main` has a role already); keyboard users must scroll it.

Example:
```html
<style>
  #article { block-size: 80vh; overflow-y: auto; scroll-snap-type: y proximity; }
  #article h2 { scroll-snap-align: start; }
  #toc [aria-current] { font-weight: bold; }
</style>
<nav id="toc" aria-label="Contents"><a href="#intro">Intro</a> <a href="#usage">Usage</a></nav>
<main id="article" tabindex="0" aria-label="Article">
  <h2 id="intro" tabindex="-1">Intro</h2><p>Text</p>
  <h2 id="usage" tabindex="-1">Usage</h2><p>Text</p>
</main>
<script>
  const links = [...document.querySelectorAll('#toc a')];
  function markLink(id) {
    links.forEach((link) => {
      if (link.hash === `#${id}`) link.setAttribute('aria-current', 'location');
      else link.removeAttribute('aria-current');
    });
  }
  document.querySelector('#article').addEventListener('scrollsnapchange', (event) => {
    if (event.snapTargetBlock) markLink(event.snapTargetBlock.id);
  });
</script>
```

Fallback: test `'onscrollsnapchange' in HTMLElement.prototype`. Else use an `IntersectionObserver` on the headings with the scroller as `root`, a `rootMargin` top of -1px and thresholds 0 and 0.9. Select the first heading whose bottom edge is more than 1px below the top of the scroll area (add `clientTop`) and call the same function. It also changes during the scroll.

Support: scroll snap events: limited, Chrome/Edge 129; not in Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/scroll-snap-realtime-feedback`.

## ui-behaviors/scroll-target-on-load

Use when: a scroll area must start at an item in the middle (today in a calendar, a featured picture).

Rules:
1. Set `scroll-initial-target: nearest` on 1 descendant of the scroller (the root is also a scroller); with several, the first in DOM order wins.
2. Set focus by script if the keyboard must start there; the property moves the view only.
3. Do not expect an animation; the scroller starts at the target.
4. Give media a size (`width` and `height` or `aspect-ratio`); the target moves otherwise after the media loads.
5. Expect a URL fragment and `scroll-start` on the container to win over it; check this if you use either.

Example:
```html
<style>
  .days { display: flex; overflow-x: auto; }
  .days .today { scroll-initial-target: nearest; }
</style>
<div class="days" role="region" aria-label="Calendar" tabindex="0">
  <div>Mon</div><div>Tue</div><div class="today">Wed</div><div>Thu</div>
</div>
<script>
  if (!CSS.supports('scroll-initial-target', 'nearest')) {
    document.querySelector('.days .today')?.scrollIntoView({ behavior: 'instant', block: 'center', inline: 'center' });
  }
</script>
```

Fallback: if `CSS.supports('scroll-initial-target', 'nearest')` is false, call `scrollIntoView()` with `instant` and `center` on `DOMContentLoaded` or in a script at the end of the body. Do not wait for images.

Support: `scroll-initial-target`: limited, Chrome/Edge 133; not in Firefox, Safari. As of 2026-11.

See also: `ui-behaviors/swipe-to-reveal`, `ui-behaviors/scroll-completion-effects`.

## ui-behaviors/scrollytelling

Use when: scroll through text sections must drive the animation of other elements.

Rules:
1. Use 2 sets: tracked sections that each name a timeline, and animated elements that each refer to 1 name; text and picture stay separate.
2. List all names in `timeline-scope` on a common ancestor (for example the root); a name is not visible in another branch otherwise.
3. Give each animated element an entry and an exit animation, for example with ranges `entry 25% cover 50%` and `exit 50% exit 75%`; 1 leaves as the next comes in.
4. Put timeline and range after the shorthand, which resets them.
5. Animate transforms and opacity; other properties cause layout or paint on each scroll.
6. For reduced motion remove the animation and make all content visible and untransformed; nothing may stay hidden.

Example:
```html
<style>
  @keyframes show { from { opacity: 0; scale: 0.8; } }
  @keyframes hide { to { opacity: 0; scale: 0.8; } }
  .story { display: grid; grid-template-columns: 1fr 1fr; }
  .stage { position: sticky; inset-block-start: 0; block-size: 100vh; }
  .step { min-block-size: 100vh; }
  @supports (animation-timeline: scroll()) and (animation-range: 0% 100%) {
    :root { timeline-scope: --step-1, --step-2; }
    .step:nth-child(1) { view-timeline: --step-1 block; }
    .step:nth-child(2) { view-timeline: --step-2 block; }
    .picture { animation: show linear both, hide linear forwards; animation-range: entry 25% cover 50%, exit 50% exit 75%; }
    .picture:nth-child(1) { animation-timeline: --step-1; }
    .picture:nth-child(2) { animation-timeline: --step-2; }
  }
  @media (prefers-reduced-motion: reduce) { .picture { animation: none; } }
</style>
<div class="story">
  <div><p class="step">Plant the seed.</p><p class="step">Water it.</p></div>
  <div class="stage"><div class="picture">Seed</div><div class="picture">Sprout</div></div>
</div>
```

Fallback: test `(animation-timeline: scroll()) and (animation-range: 0% 100%)`; the second part excludes partial support. Decoration needs no fallback, and the `scroll-timeline-polyfill` package is not complete, so do not use it. Else, only if the user does not prefer reduced motion, observe the sections with 101 thresholds and set styles on the element with the same index. The ratio is visible height divided by the smaller of section height and viewport height, limited to 1. Let the script add the class that hides the elements, so they stay visible if it does not run.

Support: scroll-driven animations: newly available, Baseline 2026-10-27 (Chrome/Edge 115, Firefox 159, Safari 26). As of 2026-11.

See also: `ui-behaviors/scroll-entry-exit-effects`, `ui-behaviors/parallax-scroll-effects`.

## ui-behaviors/search-hidden-content

Use when: content is collapsed, but find-in-page and links to text must still reach it.

Rules:
1. Use `<details>` first, because it is searchable with no script; give several the same `name` for an accordion with 1 open section.
2. Use `hidden="until-found"` for your own control style, controls in another place, or content that does not close again; `<details>` cannot do these.
3. Listen for `beforematch` on the element or an ancestor (it bubbles) and set ARIA state, classes and icons; the browser only removes the attribute. Hide the other panels again in it if they are exclusive.
4. Put borders, padding and background on an inner element; a visible rest stays otherwise when it is hidden.
5. Do not set `display` or `visibility` on the element; it stops the feature.
6. Do not use it for secret or irrelevant data, or in place of text for screen readers only; search shows the content.

Example:
```html
<div id="faq">
  <button type="button" aria-expanded="true" aria-controls="ship">Shipping</button>
  <div id="ship"><p>We ship in 2 days.</p></div>
  <button type="button" aria-expanded="false" aria-controls="refund">Refunds</button>
  <div id="refund" hidden="until-found"><p>Refunds take 5 days.</p></div>
</div>
<script>
  const faq = document.querySelector('#faq');
  function openPanel(id) {
    faq.querySelectorAll('[aria-controls]').forEach((button) => {
      const panelId = button.getAttribute('aria-controls');
      const panel = document.getElementById(panelId);
      button.setAttribute('aria-expanded', String(panelId === id));
      if (panelId === id) panel.removeAttribute('hidden');
      else panel.setAttribute('hidden', 'until-found');
    });
  }
  faq.addEventListener('beforematch', (event) => openPanel(event.target.id));
  faq.addEventListener('click', (event) => {
    const button = event.target.closest('[aria-controls]');
    if (button) openPanel(button.getAttribute('aria-controls'));
  });
</script>
```

Fallback: test `'onbeforematch' in HTMLElement.prototype`. If missing, remove `hidden` from all such elements and correct the ARIA states. For exclusive panels, show all content in sequence below, with fragment links to it. Missing support is not a reason to avoid it.

Support: `<details>`: widely available, Baseline 2020-01-15. `hidden="until-found"`: limited, Chrome/Edge 102, Firefox 148 (2026-02); not in Safari. As of 2026-11.

See also: `ui-behaviors/highlight-text-ranges`.

## ui-behaviors/sortable-table

Use when: the user must sort a data table by its column headers.

Rules:
1. Start from a full table that is readable without a script, with a button in each sortable header cell, not a clickable cell or a link; a button has the right role and keys. Plain headers have plain text with the same look.
2. Set `aria-sort` on the header cell of the sorted column only, never `none` and never on the button; 1 column is the sort column. Hide the icon from assistive technology and style it from `aria-sort`.
3. Let the button fill its cell (remove padding from cells with a button only), at least 24px with a focus ring; the target must be easy to hit and see.
4. Send 1 custom command from all buttons to the table; 1 listener then sorts with the source button.
5. Sort ascending on the first press, reverse on a repeat, start ascending on a new column; keep focus and label, so the control is predictable.
6. Compare text with a collator (numeric, base sensitivity), and numbers, dates and money as numbers from a raw `data-value`; formatted text sorts wrong. State the type on the column, and read values 1 time before the sort, which is stable.
7. Move the rows in their body; a rebuilt body, a moved header or `order` breaks state and reading order.
8. Announce 1 time in a status element that is already in the DOM; a live table is noise.
9. Treat animation (`view-transition-name: match-element`) as optional: skip it for large tables and remove it for reduced motion, because each row becomes an image.
10. On narrow screens wrap the table in a focusable scroll region named by the caption and give it a minimum width; columns stay readable.

Example:
```js
const table = document.querySelector('#stock');
const body = table.tBodies[0];
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
const canMove = 'moveBefore' in Element.prototype;
function sortBy(button) {
  const header = button.closest('th');
  const numeric = header.dataset.type === 'number';
  const order = header.getAttribute('aria-sort') === 'ascending' ? 'descending' : 'ascending';
  const read = (cell) => (numeric ? Number(cell.dataset.value) : cell.textContent.trim());
  const compare = numeric ? (a, b) => a - b : collator.compare;
  const rows = [...body.rows].map((row) => ({ row, value: read(row.cells[header.cellIndex]) }));
  rows.sort((a, b) => (order === 'ascending' ? compare(a.value, b.value) : compare(b.value, a.value)));
  rows.forEach(({ row }) => (canMove ? body.moveBefore(row, null) : body.append(row)));
  table.querySelector('th[aria-sort]')?.removeAttribute('aria-sort');
  header.setAttribute('aria-sort', order);
  document.querySelector('#stock-status').textContent = `Sorted by ${button.textContent.trim()}, ${order}.`;
}
table.addEventListener('command', (event) => {
  if (event.command === '--sort') sortBy(event.source);
});
```

Fallback: the example needs `<th scope="col" data-type="number"><button type="button" commandfor="stock" command="--sort">` and a `role="status"` element. If `commandForElement` is not in `HTMLButtonElement.prototype`, add click listeners that call the same function. Do not add them always, because a click also sends the command and 2 sorts cancel. Do not use `pointer-events: none`. Without `moveBefore()` use `append()`; without `startViewTransition()` on the element update directly.

Support: invoker commands: newly available, Baseline 2025-12-12. Element-scoped view transitions: limited, Chrome/Edge 147. `moveBefore()`: limited, Chrome/Edge 133, Firefox 144. As of 2026-11.

See also: `ui-behaviors/dynamic-sort`, `ui-behaviors/custom-button-actions`, `ui-behaviors/move-dom-element-without-losing-state`, `ui-atoms/responsive-table`, `ui-atoms/icons`.

## ui-behaviors/spatial-navigation

Use when: Arrow keys or a directional pad must move focus by visual position in a composite widget (media rows, panel grid).

Rules:
1. Use it only where a composite role agrees with the interaction, not in text flow or a simple list; users expect arrows to scroll there. Add no letter shortcuts.
2. Give the widget 1 tab stop: the active item has tabindex 0 and the others -1; Tab then leaves the widget.
3. Set the role, because a tabindex alone is not sufficient: rows of interactive elements `grid`, controls that change a panel `tablist`, suggestions for an input `combobox`, selectable options `listbox`, hierarchy `tree`, expandable hierarchy in a grid `treegrid`.
4. Take visible focusable descendants (`checkVisibility()`) as candidates, and read rectangles on each key press; a hidden element can have an empty rectangle at the origin, and cached positions or the DOM index do not show the layout.
5. Accept a candidate if its near edge is at or past the far edge of the current element, with a small tolerance; centers give wrong answers for mixed sizes.
6. Prefer candidates that overlap on the other axis (smallest gap, then center offset); else take the smallest gap plus weight times offset, weight 2 or more and tuned. This keeps moves straight.
7. Do not cancel the event without a candidate, or with a modifier, a cancelled event, focus on a non-candidate, or an innermost target that uses arrows (`:read-write`, select, range, slider). Read it from `composedPath()[0]`, because the target of a shadow root is its host.
8. Put the listener on the widget; on a move cancel, change tabindex, focus, and scroll into view with `nearest`, so the rest of the page keeps its keys.

Example:
```js
function pickNext(current, candidates, key) {
  const a = current.getBoundingClientRect();
  const sideways = key === 'ArrowLeft' || key === 'ArrowRight';
  const gaps = {
    ArrowLeft: (b) => a.left - b.right, ArrowRight: (b) => b.left - a.right,
    ArrowUp: (b) => a.top - b.bottom, ArrowDown: (b) => b.top - a.bottom,
  };
  const scored = candidates.filter((element) => element !== current).map((element) => {
    const b = element.getBoundingClientRect();
    const [start, end] = sideways ? ['top', 'bottom'] : ['left', 'right'];
    const aligned = b[start] < a[end] && b[end] > a[start];
    const offset = Math.abs(b[start] + b[end] - a[start] - a[end]) / 2;
    return { element, gap: gaps[key](b), offset, aligned };
  }).filter((item) => item.gap >= -1);
  const aligned = scored.filter((item) => item.aligned);
  if (aligned.length) return aligned.sort((m, n) => m.gap - n.gap || m.offset - n.offset)[0].element;
  return scored.sort((m, n) => m.gap + 2 * m.offset - n.gap - 2 * n.offset)[0]?.element ?? null;
}
```

Fallback: no platform feature is involved, so there is no feature test. If `checkVisibility` is not in `Element.prototype`, skip elements with an empty rectangle. Call `pickNext()` only for the 4 Arrow keys.

Support: no status is known for this guide as a whole. Verify each API. As of 2026-11.

See also: `accessibility/accessibility`, `css/css-layout`.

## ui-behaviors/swipe-to-remove

Use when: a horizontal swipe on a list row must do 1 action at once (remove, archive, mark as read, snooze).

Rules:
1. Nest list, item, track (the scroller) and content. The track is a 3-column grid of 100% columns (spacer, content, spacer), with pseudo-elements in the action color as spacers; each column is a snap target, and the alignment value has no effect at full width.
2. Use mandatory snap and `overscroll-behavior-x: none`, not pointer events; proximity rests half open, overscroll goes back in history, and pointer code loses momentum and snap.
3. Turn all of it on with a class that the script adds, also `scroll-initial-target`; the row is plain before, and the property would move the page.
4. Put the content above the icons (position, z-index, background) and the icons on the item, so they do not scroll; `contain: content` on the item clips and holds them. In forced colors paint the icon shape with `CanvasText` by a mask.
5. Observe the content with the track as root: show feedback below 0.8 visible, commit below 0.2, before the snap ends; this reacts faster. Name the side by the edge that shows (left or right) in all places, and hold the last side at rest, so the icon leaves correctly. Guard against a second commit with a class; 2 events can come for 1 row.
6. Set up a row when it first enters the viewport and stop its observer when it leaves, because layout is 0 before render; a `MutationObserver` adds new rows.
7. Give each action a visible button (24 by 24px or more, name with the item) that uses the same commit function (WCAG 2.5.1, 2.5.8); buttons shown on hover or focus must show on tap also. Delegate clicks on the list. Add no tabindex to the track: Arrow keys would commit.
8. Before removal move focus to the next row, the previous, or the heading (tabindex -1), without rows that collapse; focus is lost otherwise. If the track had focus, focus the next track, else its button.
9. Write the result into a status element that is already in the page and offer undo for a destructive action; a swipe can be a mistake.
10. Animate height to 0 and the content out (300 ms; reduced motion 150 ms, no slide), wait for `getAnimations({ subtree: true })`, then remove; a sudden jump is confusing.
11. If `GestureEvent` exists, make the row `inert` and remove it 5 s later; Safari can give the rest of the gesture to the next row. Set `role="list"`, because Safari drops list semantics with no list style.
12. For 2 actions select the handler by side, give 1 button for each, and paint the track with a 2-color gradient (local attachment, hard stop at 50%); the spacers then need no color.

Example:
```html
<style>
  .swipe .track { display: grid; grid-template-columns: 100% 100% 100%; overflow: scroll clip; scroll-snap-type: x mandatory; overscroll-behavior-x: none; scrollbar-width: none; }
  .swipe .track::before, .swipe .track::after { content: ""; scroll-snap-align: start; background: firebrick; }
  .swipe .content { scroll-snap-align: start; scroll-initial-target: nearest; background: Canvas; }
</style>
<script>
  function watchRow(item, track, content, commit) {
    const observer = new IntersectionObserver((entries) => {
      const entry = entries[entries.length - 1];
      item.classList.toggle('armed', entry.intersectionRatio < 0.8);
      if (entry.intersectionRatio >= 0.2 || item.classList.contains('leaving')) return;
      item.classList.add('leaving'); observer.disconnect();
      commit(item, entry.boundingClientRect.left > entry.rootBounds.left ? 'left' : 'right');
    }, { root: track, threshold: [0.2, 0.8] });
    observer.observe(content);
    return observer;
  }
</script>
```

Fallback: if `CSS.supports('scroll-initial-target', 'nearest')` is false, set `scrollLeft` to the track width after the class is added and before the observer starts; the script scroll counts as a swipe otherwise. A `ResizeObserver` on the track sets it again; stop it before the removal animation. Without `scrollbar-width` a scrollbar shows (optional `::-webkit-scrollbar` rule). Overscroll needs no fallback, because the track always overflows.

Support: scroll snap: widely available, Baseline 2020-01-15. Intersection observer 2019-03-25, MutationObserver 2015-07-29, ResizeObserver 2020-07-28, Web Animations 2020-09-16: widely available. `scrollbar-width`: newly available, Baseline 2024-12-11. `scroll-initial-target`: limited, Chrome/Edge 133. `overscroll-behavior` (also without overflow): limited, Chrome/Edge 144, Firefox 150. As of 2026-11.

See also: `ui-behaviors/swipe-to-reveal`, `ui-behaviors/move-dom-element-without-losing-state`.

## ui-behaviors/swipe-to-reveal

Use when: a swipe must open a panel of buttons or a side menu and start no action by itself.

Rules:
1. Make the scroller a 2-column grid with content (100%) first, then the panel, because offset 0 is then closed; use mandatory snap, because with proximity a light swipe leaves the panel half open.
2. Align content to start, a panel after it to end and a panel before it to start, where the content gets `scroll-initial-target: nearest`; the closed state must be the first state. A third column gives 2 panels.
3. Set `overscroll-behavior: chain` on the outer scroller; excess scroll goes to the parent and the panel does not bounce. `auto` chains and bounces, `contain` only bounces, `none` does neither. Leave `auto` on an inner scroll pane.
4. Use real buttons or links in the panel, named with the item, with tabindex -1 while closed; hidden controls must not take focus.
5. Give a visible trigger of at least 24 by 24px that scrolls, sets `aria-expanded` and sets the panel tabindex (0 open, -1 closed); it is the alternative to a swipe (WCAG 2.5.1). The same actions in another place are sufficient but slow. Change these states after a swipe also, with snap events and the fallback of `ui-behaviors/scroll-snap-realtime-feedback`; they are wrong otherwise.
6. On keyboard focus of the content (`focusin` with `:focus-visible`) scroll it back into view (block nearest, inline start), but not on pointer focus; a tap must not close the panel.
7. Use smooth scroll only with no motion preference, in CSS and in the script; a script `behavior` overrides the CSS. Do not move content with wheel, touch or pointer handlers; they block compositor scroll.

Example:
```html
<style>
  .row { display: grid; grid-template-columns: 100% max-content; overflow-x: auto; scroll-snap-type: x mandatory; scrollbar-width: none; overscroll-behavior: auto; overscroll-behavior: chain; }
  .row > :first-child { scroll-snap-align: start; }
  .row > [role="group"] { scroll-snap-align: end; }
  .row button { min-inline-size: 24px; min-block-size: 24px; }
</style>
<div class="row">
  <div>Invoice 12 <button type="button" class="more" aria-expanded="false">Actions for invoice 12</button></div>
  <div role="group" aria-label="Actions for invoice 12"><button type="button" tabindex="-1">Archive invoice 12</button></div>
</div>
<script>
  document.querySelectorAll('.row').forEach((row) => {
    const trigger = row.querySelector('.more');
    const controls = row.querySelectorAll('[role="group"] button');
    trigger.addEventListener('click', () => {
      const open = trigger.getAttribute('aria-expanded') !== 'true';
      const behavior = matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth';
      row.scrollTo({ left: open ? row.scrollWidth : 0, behavior });
      trigger.setAttribute('aria-expanded', String(open));
      controls.forEach((control) => { control.tabIndex = open ? 0 : -1; });
    });
  });
</script>
```

Fallback: without `chain` the browser keeps `auto`, which still chains; write `auto` directly before `chain` if another rule sets `contain` or `none`. With a leading panel and `CSS.supports('scroll-initial-target', 'nearest')` false, call `scrollTo()` on load with `behavior: 'instant'` and the content's `offsetLeft` (the row must be the offset parent). `scrollbar-width` is cosmetic. In a right-to-left row negate `left`.

Support: `scroll-initial-target`: limited, Chrome/Edge 133. `overscroll-behavior`: limited, Chrome/Edge 144, Firefox 150; there is no separate data for `chain`, so verify it. Scroll snap: widely available, Baseline 2020-01-15. `scrollbar-width`: newly available, Baseline 2024-12-11. As of 2026-11.

See also: `ui-behaviors/swipe-to-remove`, `ui-behaviors/scroll-snap-realtime-feedback`, `ui-behaviors/scroll-target-on-load`, `ui-atoms/pull-to-reveal`.
