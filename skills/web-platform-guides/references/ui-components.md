# UI components

Composed components. Support data is as of 2026-11.

## ui-components/accordion

Use when: you build a set of sections that open and close.

Rules:
1. Use adjacent `details` elements. Label the group only if it is a distinct page section, and do not make each item a region, because too many regions are noise.
2. Do not put headings in `summary`, because some screen readers drop them. If items need headings, use rule 8.
3. Do not add arrow keys, roving focus or Home/End, because users scroll with those keys.
4. Avoid exclusive groups, because users cannot compare items and content moves. If you need one, give all items the same `name`.
5. To keep 1 item open (only if the layout needs it), cancel the click on its open summary, set `aria-disabled`, and keep it focusable without hover style, so it does not look active.
6. Give an expand-all button `aria-expanded`, true only when all items are open. Its label shows the next action. Derive the state from the items, so it cannot go out of step.
7. Remove the marker with `list-style: none` and rotate 1 mask icon in `::before`, next to the label, with motion allowed only. 1 icon stays simpler than 2.
8. With headings: a heading holds a button with `aria-expanded`, then content with `hidden="until-found"`. Update the button on `beforematch`, because a find opens it. Exclusive behavior needs script.
9. Animate `block-size` and `content-visibility` on `::details-content` for about 0.3s with `overflow: clip` and `contain: layout`, so content does not spill.
10. Closed content stays findable. To exclude it, use `display: none` with a start size in `@starting-style`.

Example:
```html
<section aria-labelledby="help">
  <h2 id="help">Help</h2>
  <details><summary>Returns</summary><p>You have 30 days.</p></details>
  <details><summary>Shipping</summary><p>We ship in 2 days.</p></details>
</section>
<style>
  :root { interpolate-size: allow-keywords; }
  summary { list-style: none; }
  summary::before { content: "" / ""; display: inline-block; inline-size: 1em; block-size: 1em; background: currentColor; mask: url("/icons/chevron.svg") center / contain no-repeat; }
  details[open] > summary::before { rotate: 90deg; }
  details::details-content { block-size: 0; overflow: clip; contain: layout; }
  details[open]::details-content { block-size: auto; }
  @media (prefers-reduced-motion: no-preference) {
    details::details-content { transition: block-size 0.3s, content-visibility 0.3s; transition-behavior: allow-discrete; }
  }
</style>
```

Fallback: without `'name' in HTMLDetailsElement.prototype`, items stay open; a capture-phase `toggle` listener can close others. Without `@supports (interpolate-size: allow-keywords)`, items open at once. Without `until-found`, it acts as plain hidden.

Support: exclusive details newly available since 2024-09-03. `::details-content` since 2025-09-16 (Chrome 131, Firefox 143, Safari 18.4). `transition-behavior` since 2024-08-06 (Chrome 117, Firefox 129, Safari 17.4). `interpolate-size` limited (Chrome 129, Edge 129). `until-found` limited (Chrome 102, Edge 102, Firefox 148). Invoker commands newly available since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2).

See also: ui-components/tabs, ui-atoms/icons.

## ui-components/app-menu-bar

Use when: an app needs a File, Edit, View command bar.

Rules:
1. Use it for an app command bar only. Site navigation and unrelated menu buttons have other keyboard behavior.
2. Put `role="menubar"` with a label on the container. Each trigger has `role="menuitem"` and stands directly before its popover, so focus order follows. Style 1 strip with a visible expanded state.
3. Use 1 tab stop. Left and Right move between triggers and wrap; Home and End enter the menu, as users expect from app menus.
4. Focus on a trigger previews its menu with focus still on the trigger. Enter and Space close the preview (native toggle, do not intercept). ArrowDown enters the first item.
5. In an open menu, Left and Right switch to the next menu as a preview; Right on an item without a submenu does the same. This keeps 1 movement model.
6. Pointer over another trigger switches only if a menu is open, so hover alone opens nothing. Tab closes all.
7. Ignore focus that returns from the same menu or from another window, or the menu reopens. Outside-focus handlers treat the bar as inside.
8. Do not animate a switch between open menus; use a `:has()` rule under allowed motion, because the bar must feel instant.

Example:
```html
<div class="bar" role="menubar" aria-label="Document">
  <button type="button" role="menuitem" id="file" aria-haspopup="menu" aria-expanded="false" command="toggle-popover" commandfor="file-menu">File</button><div id="file-menu" popover="auto" aria-labelledby="file"><div focusgroup="menu nomemory"><button type="button">New</button></div></div>
  <button type="button" role="menuitem" id="edit" tabindex="-1" aria-haspopup="menu" aria-expanded="false" command="toggle-popover" commandfor="edit-menu">Edit</button><div id="edit-menu" popover="auto" aria-labelledby="edit"><div focusgroup="menu nomemory"><button type="button">Undo</button></div></div>
</div>
<script>
  const bar = document.querySelector(".bar"), triggers = [...bar.querySelectorAll(":scope > [role=menuitem]")];
  const menuOf = (trigger) => document.getElementById(trigger.getAttribute("commandfor"));
  const show = (trigger) => { if (!menuOf(trigger).matches(":popover-open")) menuOf(trigger).showPopover({ source: trigger }); };
  const go = (trigger) => { triggers.forEach((item) => { item.tabIndex = item === trigger ? 0 : -1; }); trigger.focus(); show(trigger); };
  triggers.forEach((trigger) => {
    trigger.addEventListener("focus", ({ relatedTarget: from }) => { if (from && !menuOf(trigger).contains(from) && trigger.matches(":focus-visible")) show(trigger); });
    trigger.addEventListener("pointerenter", () => { if (bar.querySelector(":popover-open") && !menuOf(trigger).matches(":popover-open")) go(trigger); });
    menuOf(trigger).addEventListener("toggle", ({ newState }) => trigger.setAttribute("aria-expanded", String(newState === "open")));
  });
  bar.addEventListener("keydown", (event) => {
    const at = triggers.findIndex((item) => item === event.target || menuOf(item).contains(event.target)), step = { ArrowRight: 1, ArrowLeft: -1 }[event.key], items = menuOf(triggers[at]).querySelectorAll("button");
    if (step) { event.preventDefault(); go(triggers.at((at + step) % triggers.length)); }
    else if (event.key === "Tab") menuOf(triggers[at]).hidePopover();
    else if (event.target === triggers[at] && ["ArrowDown", "Home", "End"].includes(event.key)) { event.preventDefault(); show(triggers[at]); items[event.key === "End" ? items.length - 1 : 0].focus(); }
  });
</script>
```

Fallback: without `'focusGroup' in HTMLElement.prototype`, add keys and roles from script. Without `'commandForElement' in HTMLButtonElement.prototype`, use `popovertarget`. Without `@supports (position-area: block-end)`, position from script, flip and clamp. Without `:has()`, use a class. Replace `sign()` with `clamp()`. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`.

Support: `focusgroup` limited (Chrome 150, Edge 150). Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). Invoker commands since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2). Full anchor positioning limited (Chrome 157, Edge 157, Safari 27). `:has()` widely available since 2023-12-19 (Chrome 105, Firefox 121, Safari 15.4). `sign()` newly available since 2025-06-26.

See also: ui-components/menu, ui-components/toolbar.

## ui-components/breadcrumbs

Use when: you show the path to the current page.

Rules:
1. Use a labelled `nav` with an ordered list, so the order is exposed. The last item is a link with `aria-current="page"`.
2. Make separators in CSS with empty alternative text, so they are not announced. Keep them out of markup.
3. Keep a separator in every style, unless an arrow or slant shows direction, because pills alone look like tabs.
4. Give text 4.5:1 contrast, the current page a cue that is not color, and links an underline at rest or on hover and focus, so links are recognizable.
5. Do not wrap a bar. Stack it in a column by a container query with a chevron that points down, so the order stays clear.
6. For shaped segments use `corner-shape: bevel` with logical corners, which mirror in right-to-left. Use `border-shape` only for a concave edge, with a mirror.
7. Overlapped segments need a reverse stacking order and a lift for the focused link. Use a negative outline offset on clipped shapes, or the outline is cut.
8. Restore borders and underline in `forced-colors`, because backgrounds go away.
9. Optional: put a sibling menu on a separate button next to the link, collapse the middle of long trails, and keep the current page untruncated, so users still see where they are.

Example:
```html
<nav class="trail" aria-label="Breadcrumb">
  <ol>
    <li><a href="/">Home</a></li>
    <li><a href="/shoes">Shoes</a></li>
    <li><a href="/shoes/trail" aria-current="page">Trail shoes</a></li>
  </ol>
</nav>
<style>
  .trail { container-type: inline-size; }
  .trail ol { display: flex; gap: 0.5rem; list-style: none; padding: 0; }
  .trail li + li::before { content: "\203A" / ""; margin-inline-end: 0.5rem; }
  .trail [aria-current] { font-weight: 700; }
  @container (inline-size < 20rem) {
    .trail ol { flex-direction: column; }
    .trail li + li::before { content: "\2304" / ""; }
  }
</style>
```

Fallback: keep shape rules in `@supports (corner-shape: bevel)` and test `sibling-index()` also; the base style is rectangles with separators. Without `border-shape`, use `clip-path`, and drop it in forced colors.

Support: `corner-shape` limited (Chrome 139, Edge 139). `border-shape` limited (Chrome 147, Edge 147). Sibling functions newly available since 2026-08-18 (Chrome 138, Firefox 154, Safari 26.2).

See also: ui-components/menu, ui-atoms/single-line-overflow, ui-components/navbar.

## ui-components/card

Use when: you build a card for content, a link or a choice.

Rules:
1. Use `article` as root with media, header, content and footer as direct children in that order, and no wrapper for a single element, so layout rules reach each part.
2. Make the full card a link only if it holds no other interactive element, with short text, because all of it becomes the link name.
3. With more actions, put the link in the heading and stretch its hit area with a pseudo-element. Raise other links and buttons with `position` and `z-index`, not their containers, which would cover the link.
4. Use 1 stretched link per card, or the areas overlap. Style hover and focus on the card.
5. Give a read-more link a distinct name, for example with hidden words that start with the visible text. Do not repeat the heading URL without need.
6. Use a button if the card does an action, and a `label` with a native checkbox or radio for a choice, so the role is correct. A dropdown of cards uses a native select.
7. Style selection with `:has(:checked)` without a layout change. If the control is hidden, add a non-color cue.
8. Adapt by a container query on the card, not its parent, because the card width decides. Put media beside content only in cards with media.
9. For equal rows, span 4 `subgrid` tracks with 1 element for each, so parts align between cards.
10. Use `alt=""` on decorative images. Do not reorder with `order`, because focus and reading order stay.

Example:
```html
<article class="card">
  <img class="media" src="/hut.jpg" alt="">
  <header><h3><a href="/hut">Mountain hut</a></h3></header>
  <p>Sleeps 6 people.</p>
  <footer><button type="button">Save hut</button></footer>
</article>
<style>
  .card { container-type: inline-size; position: relative; display: grid; grid-template-columns: 2fr 3fr; }
  .card > * { grid-column: 1 / -1; }
  .media { inline-size: 100%; aspect-ratio: 4 / 3; object-fit: cover; }
  .card h3 a::after { content: ""; position: absolute; inset: 0; }
  .card button { position: relative; z-index: 1; }
  .card:focus-within { outline: 2px solid; }
  @container (inline-size > 30rem) {
    .card:has(> .media) > * { grid-column: 2; }
    .card > .media.media { grid-column: 1; grid-row: 1 / span 3; }
  }
</style>
```

Fallback: no feature test is recorded. Without `subgrid`, cards stay unaligned and usable.

Support: no support data is recorded for this guide. Check `:has()`, container queries and `subgrid` for your target browsers.

See also: forms/select-layouts, forms/form-basics.

## ui-components/carousel

Use when: you build a finite row of slides with previous, next and marker controls.

Rules:
1. Use native scroll with mandatory snap, so touch and keys work. Contain overscroll on the scrolling axis only, because the shorthand can block page scroll.
2. Name the region and label each slide with its place, such as 2 of 4, localized, so users know the length.
3. Use real buttons for previous and next and 1 marker button per slide. Do not use `::scroll-button()` or `::scroll-marker` for now.
4. Make targets at least 24 by 24 CSS px with 3:1 contrast, and give the active marker a cue that is not color, so all users can find and hit them.
5. Announce the settled slide in a hidden polite status, not on load, because nothing changed yet.
6. If a button becomes disabled and loses focus, focus the other one. Looping is the default with 3 or more slides.
7. Find the current slide from the scroll position and scroll by its offset. A fixed width or an index breaks with reordered slides; use visual order. Do not let `scrollIntoView` scroll the page.
8. Update the active marker in a throttled scroll listener (`requestAnimationFrame`) and at once from the pending target on a click. Skip the listener during a scripted scroll, so it does not jump.
9. Settle in 1 handler on `scrollend`, and ignore a settle of an older scroll.
10. Loop with `order` on the first and last slide only, from a custom property for the current index. Do not clone slides. Compensate scroll in the same task, with snap off and overflow locked for 2 frames. Marker clicks first return to DOM order.
11. Put smooth scroll in a no-preference motion query, and `tabindex="0"` on the track, so keyboard users can scroll it.

Example:
```html
<section class="rooms" aria-roledescription="carousel" aria-label="Rooms">
  <button type="button" data-step="-1">Previous</button> <button type="button" data-step="1">Next</button>
  <div class="track" tabindex="0" role="group" aria-label="Slides"><div role="group" aria-roledescription="slide" aria-label="1 of 2">Garden room</div><div role="group" aria-roledescription="slide" aria-label="2 of 2">Roof room</div></div>
  <p role="status" style="position: absolute; clip-path: inset(50%)"></p>
</section>
<style>
  .track { display: flex; overflow-x: auto; overscroll-behavior-x: contain; scroll-snap-type: x mandatory; } .track > * { flex: 0 0 100%; scroll-snap-align: start; }
  @media (prefers-reduced-motion: no-preference) { .track { scroll-behavior: smooth; } }
</style>
<script>
  const rooms = document.querySelector(".rooms"), track = rooms.querySelector(".track"), slides = [...track.children];
  const offset = (slide) => slide.getBoundingClientRect().left - track.getBoundingClientRect().left;
  const current = () => slides.reduce((best, slide, i) => (Math.abs(offset(slide)) < Math.abs(offset(slides[best])) ? i : best), 0);
  const moveTo = (slide) => { if (slide) track.scrollBy({ left: offset(slide) }); };
  rooms.querySelectorAll("[data-step]").forEach((button) => button.addEventListener("click", () => moveTo(slides[current() + Number(button.dataset.step)])));
  track.addEventListener("scrollend", () => { rooms.querySelector("[role=status]").textContent = slides[current()].ariaLabel; });
</script>
```

Fallback: if `'onscrollend' in window` is false, debounce `scroll`. Without `sibling-count()`, set a property for the child count from script. Native scroll works without script.

Support: scroll snap widely available since 2020-01-15. `scroll-behavior` widely available since 2022-03-14. `scrollend` newly available since 2025-12-12 (Chrome 114, Firefox 109, Safari 26.2). Snap events limited (Chrome 129, Edge 129). Sibling functions since 2026-08-18. `overscroll-behavior` limited (Chrome 144, Edge 144, Firefox 150; not in Safari).

See also: ui-atoms/carousel-effects, ui-atoms/scroll-hints.

## ui-components/checkbox

Use when: you style a checkbox.

Rules:
1. Use `accent-color` for simple color and `appearance: none` for a custom shape, because the first keeps the native control.
2. Give a custom box an explicit size, for example 1.25em, with a 0.7em mark in `::before` as a mask. Scale the mark from 0 (150ms) under allowed motion, so it does not disturb users.
3. Set the mark to a system color in `forced-colors`, or it can disappear.
4. Set `indeterminate` in script, because no attribute exists, and give it its own look.
5. Keep a visible focus outline at 3:1, and 3:1 for the checked and mixed colors, so state stays clear.
6. Make the hit target at least 44px through the label. Show disabled with opacity and cursor.
7. Test both schemes, because Safari can keep a white or black mark on `accent-color` and darken the accent.

Example:
```html
<label class="tick"><input type="checkbox" name="terms"> Accept terms</label>
<style>
  .tick { display: inline-flex; align-items: center; gap: 0.5em; min-block-size: 44px; }
  .tick input { appearance: none; display: grid; place-content: center; inline-size: 1.25em; block-size: 1.25em; border: 2px solid #595f69; }
  .tick input::before { content: ""; inline-size: 0.7em; block-size: 0.7em; scale: 0; background: #0b5cad; mask: url("/icons/tick.svg") center / contain no-repeat; }
  .tick input:checked::before { scale: 1; }
  .tick input:indeterminate::before { scale: 1 0.3; mask: none; }
  .tick input:focus-visible { outline: 3px solid #0b5cad; outline-offset: 2px; }
  .tick input:disabled { opacity: 0.5; cursor: not-allowed; }
  @media (prefers-reduced-motion: no-preference) { .tick input::before { transition: scale 150ms; } }
  @media (forced-colors: active) { .tick input::before { background: CanvasText; } }
</style>
```

Fallback: `accent-color` is an enhancement (`@supports (accent-color: auto)`); without it the default color shows. Masks are widely available.

Support: `accent-color` limited (Chrome 93, Edge 93, Firefox 92, Safari 26.2). Masks are Baseline widely available since 2023-12-07.

See also: forms/accent-color, forms/switch, forms/form-basics.

## ui-components/context-menu

Use when: an item has secondary actions on right-click or a menu button.

Rules:
1. Use right-click plus a visible button, or a visible button only. Right-click alone is not enough unless the same actions exist elsewhere, because keyboard and touch users miss it.
2. Give each item its own menu and id, so names and state match.
3. On right-click, move a zero-size fixed element to the pointer (physical left and top), open with `showPopover({ source })` and focus the first item. Cancel the native menu on `contextmenu`, and open on `pointerup` of button 2 or with Ctrl, so the release does not close it.
4. Do not rely on long press; for example iOS Safari does not have it.
5. Keep the button visible, not only on hover, at least 24 by 24px (keep the 24px circle near other targets) and named with the item. Keep `aria-expanded` in sync.
6. To place by source, store the source tag on `beforetoggle`, because it is set before the menu paints.
7. Build the content with an inner `div focusgroup="menu nomemory"`, so arrow keys and native menu semantics work.

Example:
```html
<div class="row">Report.pdf
  <button type="button" id="more" aria-label="Actions for Report.pdf" aria-haspopup="menu" aria-expanded="false" command="toggle-popover" commandfor="acts">&hellip;</button>
  <span id="point"></span>
  <div id="acts" popover="auto" aria-label="Actions for Report.pdf"><div focusgroup="menu nomemory"><button type="button">Rename</button><button type="button">Delete</button></div></div>
</div>
<style>
  #more { min-inline-size: 24px; min-block-size: 24px; } #point { position: fixed; }
  @supports (position-area: block-end) { #acts { inset: auto; margin: 0; position-area: block-end span-inline-end; position-try: flip-block, flip-inline; } #acts[data-from="SPAN"] { position-area: bottom span-right; } }
</style>
<script>
  const row = document.querySelector(".row"), acts = document.querySelector("#acts"), more = document.querySelector("#more"), point = document.querySelector("#point");
  row.addEventListener("contextmenu", (event) => event.preventDefault());
  row.addEventListener("pointerup", (event) => {
    if (acts.contains(event.target) || (event.button !== 2 && !event.ctrlKey)) return;
    Object.assign(point.style, { left: `${event.clientX}px`, top: `${event.clientY}px` });
    acts.showPopover({ source: point });
    acts.querySelector("button").focus();
  });
  acts.addEventListener("beforetoggle", (event) => { if (event.newState === "open") acts.dataset.from = event.source?.tagName ?? ""; });
  acts.addEventListener("toggle", (event) => more.setAttribute("aria-expanded", String(event.newState === "open" && acts.dataset.from === "BUTTON")));
</script>
```

Fallback: without `@supports (position-area: block-end)`, set inset from script; it does not handle overflow. Without `'commandForElement' in HTMLButtonElement.prototype`, use `popovertarget`. Without `ToggleEvent.source` (test `'source' in ToggleEvent.prototype`), set `position-area` in the trigger code. Without `'focusGroup' in HTMLElement.prototype`, add arrow keys and roles. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`.

Support: Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). Invoker commands since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2). `position-area` since 2026-01-13 (Chrome 129, Edge 129, Firefox 147, Safari 26); full anchor positioning limited (Chrome 157, Edge 157, Safari 27). `ToggleEvent.source` since 2026-05-11 (Chrome 140, Edge 140, Firefox 145, Safari 26.5). `focusgroup` limited (Chrome 150, Edge 150).

See also: ui-components/menu, ui-atoms/anchored-panel.

## ui-components/copy-button

Use when: a user copies text from a code block or field.

Rules:
1. Name each button with its content, so repeated buttons differ. Do not add a label that differs from visible text. Target at least 24 by 24px with minimum sizes.
2. Let 1 function copy. Use `value` for fields and trimmed `innerText` for others, because it keeps line breaks.
3. Show success and failure with short text and an icon change in 1 element outside the button that is also the live region. Hide it by opacity, not `display: none`, so it announces.
4. Clear it after about 2s and reset the timer on repeat clicks. Do not disable the button, because focus would be lost.
5. If VoiceOver must repeat the same text, append a no-break space on every second one.
6. For a selection popover use `popover="manual"` above the selection, for fine pointers only, with the text saved. Cancel `pointerdown` on it, or the selection clears. Do not hide it when feedback ends. On Escape move focus to the container first.
7. Hide repeated buttons by opacity in a hover query, and reveal them on hover, focus-within and during feedback. Keep them visible on no-hover devices. Do not use `display: none`, which blocks focus.
8. Reserve inline-end padding and make the button background mostly opaque, so text stays readable.

Example:
```html
<div class="snippet">
  <pre><code id="run">make test</code></pre>
  <button type="button" command="--copy" commandfor="run" aria-label="Copy test command">Copy</button>
  <span role="status"></span>
</div>
<style>
  .snippet { position: relative; padding-inline-end: 5rem; }
  .snippet button { min-inline-size: 24px; min-block-size: 24px; }
  .snippet [role="status"] { opacity: 0; } .snippet [role="status"].on { opacity: 1; }
</style>
<script>
  let timer;
  document.addEventListener("command", async ({ command, target, source }) => {
    if (command !== "--copy") return;
    const status = source.parentElement.querySelector("[role=status]");
    const text = "value" in target ? target.value : target.innerText.trim();
    try { await navigator.clipboard.writeText(text); status.textContent = "Copied"; } catch { status.textContent = "Copy failed"; }
    status.classList.add("on");
    clearTimeout(timer);
    timer = setTimeout(() => { status.classList.remove("on"); status.textContent = ""; }, 2000);
  }, true);
</script>
```

Fallback: if `'CommandEvent' in window` is false, a click listener reads the target; install only 1 path. `writeText` needs HTTPS, and the failure path handles a missing clipboard. `document.execCommand` is a last resort for hosts you do not control.

Support: `writeText` widely available since 2020-03-24 (Chrome 66, Firefox 63, Safari 13.1). Invoker commands newly available since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2). Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3).

See also: ui-atoms/icons.

## ui-components/dark-mode-toggle

Use when: users can override the system color scheme.

Rules:
1. Prefer no visible toggle, because most sites follow the system. Put one in settings if needed.
2. Store no value for system, else `light` or `dark`. Remove the stored value for system, so later system changes apply.
3. Map the `meta` value to the root with `:has()`, because the tag is only a hint and root `color-scheme` wins. Keep `light dark` as root base.
4. Apply the stored value in a small inline script after the `meta` tag (no module, no defer), to prevent a flash. Storage can throw, so a `try` is optional.
5. Listen to `storage` for other tabs. Do not drop the stored value when the system matches it, because the user chose it.
6. In small toggles use 2 states: system and the opposite of what is shown. Store the target only if it differs from the system, else remove the value.
7. In settings 3 states are allowed. Show what the system value is now, so the choice is clear.
8. For non-color values combine the media query with a root selector, and put both option texts in markup. Do not rely only on a script class, which is late.
9. Use 2 media elements instead of hiding a `source` with CSS, which has no effect.

Example:
```html
<meta name="color-scheme" content="light dark">
<script>
  const meta = document.querySelector("meta[name=color-scheme]");
  const apply = () => { meta.content = localStorage.getItem("scheme") ?? "light dark"; };
  apply(); addEventListener("storage", apply);
</script>
<style>
  :root { color-scheme: light dark; background: light-dark(#fff, #14171c); }
  :root:has(meta[content="light"]) { color-scheme: light; } :root:has(meta[content="dark"]) { color-scheme: dark; }
  :root:has(meta[content="dark"]) .to-dark, .to-light { display: none; } :root:has(meta[content="dark"]) .to-light { display: inline; }
  @media (prefers-color-scheme: dark) { :root:has(meta[content="light dark"]) .to-dark { display: none; } :root:has(meta[content="light dark"]) .to-light { display: inline; } }
</style>
<button type="button" id="scheme"><span class="to-dark">Use dark</span><span class="to-light">Use light</span></button>
<script>
  document.querySelector("#scheme").addEventListener("click", () => {
    const system = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    const target = (localStorage.getItem("scheme") ?? system) === "dark" ? "light" : "dark";
    if (target === system) localStorage.removeItem("scheme"); else localStorage.setItem("scheme", target);
    apply();
  });
</script>
```

Fallback: without script the site follows the system. No feature test is recorded.

Support: no support data is recorded for this guide. Check `light-dark()` and `:has()` for your target browsers.

See also: ui-atoms/component-color-scheme.

## ui-components/dialog

Use when: you add a modal or non-modal dialog.

Rules:
1. Make a blocking dialog a native modal. Do not add `role`, `aria-modal`, a focus trap, `inert` or an Escape handler, because the browser gives them.
2. Make a non-blocking panel a `dialog` with popover, or `show()` if it must not be in the top layer, with a close button. A menu or tooltip is not a dialog.
3. Name it with `aria-labelledby` or a label. Put `autofocus` on the first field or, in a destructive confirmation, on the safe action. The browser returns focus on close.
4. Choose `closedby`: `any`, `closerequest` (the modal default) or `none`. For unsaved forms use `none` with a confirmation step and keep the guard in `cancel`, so data is not lost.
5. Close with a form button or the close command, and use `requestClose()` for cancel logic. Read `returnValue` on close and reset it, because browsers differ.
6. When a close is prevented, show text linked from the focused control, and reserve its space, so controls do not move under the pointer.
7. Put `overscroll-behavior: contain` on the modal and on the backdrop (with hidden overflow). Do not lock `html` or `body`.
8. Do not set `display` on `dialog` without `[open]`, or a closed dialog shows.
9. A main heading in a modal can be level 1. A non-modal dialog must not fully cover a focused element (WCAG 2.4.11).

Example:
```html
<button type="button" command="show-modal" commandfor="remove">Delete file</button>
<dialog id="remove" aria-labelledby="remove-title" closedby="closerequest">
  <h1 id="remove-title">Delete this file?</h1>
  <form method="dialog">
    <button value="cancel" autofocus>Keep file</button>
    <button value="delete">Delete file</button>
  </form>
</dialog>
<style>
  dialog:modal, dialog::backdrop { overscroll-behavior: contain; }
  dialog::backdrop { overflow: hidden; }
</style>
<script>
  const dialog = document.querySelector("#remove");
  dialog.addEventListener("close", () => {
    if (dialog.returnValue === "delete") document.dispatchEvent(new Event("file-delete"));
    dialog.returnValue = "";
  });
</script>
```

Fallback: if `'closedBy' in HTMLDialogElement.prototype` is false, `any` needs a pointerdown and a pointerup outside the rectangle; require both, so a drag does not close. If `'commandForElement' in HTMLButtonElement.prototype` is false, use a click listener with `showModal()`, or `invokers-polyfill`. For popover panels without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`.

Support: `closedby` limited (Chrome 134, Edge 134, Firefox 141; not in Safari). Invoker commands newly available since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2). Popover since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). `overscroll-behavior` limited (Chrome 144, Edge 144, Firefox 150; not in Safari).

See also: ui-components/navigation-drawer, ui-components/menu.

## ui-components/spinner

Use when: you show work of unknown length.

Rules:
1. Use a labelled `progress` without `value`, because it announces an indeterminate state.
2. Hide the native parts and draw an arc with a conic gradient, clipped with `border-area`, which makes the ring.
3. Rotate in a linear 1.5s cycle. Add a 3s arc-length animation only where registered properties exist, because other browsers cannot interpolate it.
4. In reduced motion slow the rotation to 6s and drop the arc animation. Do not stop it, so users see activity.
5. In forced colors set `forced-color-adjust: none` and use system colors, or the gradient goes away.
6. For a known length use a progress ring, because it says more.

Example:
```html
<progress class="spinner" aria-label="Loading results"></progress>
<style>
  .spinner {
    appearance: none; inline-size: 3rem; block-size: 3rem; border: 0.4rem solid transparent; border-radius: 50%;
    --arc: #0b5cad; background: conic-gradient(var(--arc) 70%, #0000 0) border-box;
    background-clip: border-area; animation: turn 1.5s linear infinite;
  }
  .spinner::-webkit-progress-bar { background: none; }
  .spinner::-webkit-progress-value { background: none; }
  .spinner::-moz-progress-bar { background: none; }
  @keyframes turn { to { rotate: 1turn; } }
  @supports not (background-clip: border-area) {
    .spinner { background-clip: border-box; mask-image: radial-gradient(closest-side, #0000 calc(100% - 0.4rem), #000 0); }
  }
  @media (prefers-reduced-motion: reduce) { .spinner { animation-duration: 6s; } }
  @media (forced-colors: active) { .spinner { forced-color-adjust: none; --arc: CanvasText; } }
</style>
```

Fallback: in `@supports not (background-clip: border-area)`, mask the center with a radial gradient. Without `@property`, only the rotation runs.

Support: registered properties newly available since 2024-07-09. `border-area` limited (Chrome 150, Edge 150, Safari 18.2; not in Firefox).

See also: ui-components/progress-ring, ui-components/progress.

## ui-components/hovercard

Use when: a link shows a rich preview on hover or focus.

Rules:
1. Put `interestfor` on the link with the id of a `popover="hint"`, because a hint does not close other popovers.
2. Show only extra information that users can get elsewhere, with no second link to the same page, because touch and some screen readers miss it.
3. Set ARIA by case. The hint repeats the name: add nothing. The trigger has no name: `aria-labelledby`. Activation also opens the hint: `role="tooltip"` with `aria-expanded`. Otherwise `role="tooltip"` with `aria-describedby`, never `aria-expanded`.
4. Add no activation hint to a control with its own `aria-expanded`. Do not move focus on interest (WCAG 3.2.1). Leave out live regions and `aria-haspopup`. Author ARIA wins.
5. Wire this at DOM ready, before the polyfill. Sync `aria-expanded` from `toggle` in the capture phase, because it does not bubble.
6. Do not put essential text there. A hidden popover is a valid description, but some screen readers skip descriptions.
7. Keep the 0.5s default delay. Set 0s for the next trigger while one is open, in a small `:has()` scope, so scanning is quick.
8. Animate with `@starting-style` and discrete `display` and `overlay`, under allowed motion. Keep the discrete declaration separate, because an unknown keyword drops a shorthand.
9. Optional morph: use `@view-transition`, assign names only while open, match them on the next page, and block first render (`link rel="expect"`, `blocking="render"`) until the main content exists.

Example:
```html
<p class="refs"><a href="/people/ada" interestfor="ada" aria-describedby="ada">Ada Lovelace</a></p>
<div id="ada" popover="hint" role="tooltip"><strong>Ada Lovelace</strong><p>Wrote notes on the Analytical Engine.</p></div>
<style>
  .refs:has(a:interest-source) a { interest-delay-start: 0s; }
  #ada { opacity: 0; }
  #ada:popover-open { opacity: 1; }
  @supports (position-area: block-end) { #ada { inset: auto; margin: 0.5rem 0; position-area: block-end; position-try-fallbacks: flip-block; } }
  @media (prefers-reduced-motion: no-preference) {
    #ada { transition: opacity 0.4s, display 0.4s, overlay 0.4s; transition-behavior: allow-discrete; }
    @starting-style { #ada:popover-open { opacity: 0; } }
  }
</style>
```

Fallback: if `interestForElement` is not in `HTMLButtonElement.prototype`, load the `interestfor` polyfill; it uses classes and custom properties in place of the pseudo-classes and delay properties. Without hint, the value acts as manual. Without anchor positioning, keep the reset in `@supports`. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`. The link still navigates.

Support: interest invokers limited (Chrome 149, Edge 149). `popover="hint"` limited (Chrome 151, Edge 151, Firefox 153; not in Safari). Cross-document view transitions limited (Chrome 126, Edge 126, Safari 18.2). Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). `position-area` since 2026-01-13 (Chrome 129, Edge 129, Firefox 147, Safari 26); full anchor positioning limited (Chrome 157, Edge 157, Safari 27).

See also: ui-atoms/anchored-tooltip, ui-components/toolbar.

## ui-components/menu

Use when: a button, item or pointer opens a list of commands that users move through with arrow keys.

Rules:
1. Use the menu model only with arrow keys, Home/End and Escape, because the roles promise them. A short list of links is navigation without menu roles. Content does not decide the role; buttons and links can mix.
2. Put `focusgroup="menu nomemory"` on an inner `div`, not on the popover, and add no menu roles, because native inference gives them. `nomemory` reopens at the first item.
3. Open through `commandfor` and put each popover directly after its trigger, for focus order. Do not use `popovertarget` in native support.
4. Without a trigger, open with `showPopover({ source })`; for a point use a zero-size fixed element. Name it with a label.
5. Place it below the trigger with flips; a submenu goes beside its item. Let the last fallback be below and able to shrink, because the browser passes over each one that overflows.
6. Keys: Enter or Space opens and enters; ArrowDown enters; focus does not open. A pointer open keeps focus on the trigger. Home/End need script. Left and Escape close 1 level and return focus. Tab leaves and closes.
7. Preview a submenu on focus, after a short delay for pointer focus, so passing over does not flash. Right enters. Enter on a preview closes it.
8. Move focus in `toggle`, not in `command`, because the popover is not yet open there. Restore focus to submenu triggers from script. Set `aria-expanded` only in `toggle`.
9. A safe triangle stays for about 300ms after the pointer rests, on hover devices only, so diagonal moves work. Draw it with `clip-path` and place it from script.
10. Close all on outside focus. A chosen command closes all; checkable items wait 300ms, so users see the mark. Enter toggles and closes a checkbox; Space toggles and stays; a radio closes on either.
11. Separators are `hr`, and radios go in a named group. Draw the mark from `aria-checked` in a fixed slot, so text aligns; do not use subgrid rows. Hide a trailing hint from assistive technology.
12. A submenu trigger does not also run a command; 2 results would surprise users.
13. Optional motion: below 150ms, opacity and a small translate, faster on open. Typeahead and flash are not included.
14. Test keyboard, pointer, submenu diagonal, 375px width, check marks and console errors.

Example:
```html
<button type="button" id="acts" aria-haspopup="menu" aria-expanded="false" command="toggle-popover" commandfor="acts-menu">Actions</button>
<div id="acts-menu" popover="auto" aria-labelledby="acts">
  <div focusgroup="menu nomemory"><button type="button">Duplicate</button><hr><button type="button">Delete</button></div>
</div>
<style>@supports (position-area: block-end) { #acts-menu { inset: auto; margin: 0; position-area: block-end span-inline-end; position-try-fallbacks: flip-block, flip-inline; } }</style>
<script>
  const trigger = document.querySelector("#acts"), menu = document.querySelector("#acts-menu"), items = [...menu.querySelectorAll("button")]; let keyed = false;
  trigger.addEventListener("click", (event) => { keyed = event.detail === 0; });
  trigger.addEventListener("keydown", (event) => { if (event.key === "ArrowDown") { event.preventDefault(); keyed = true; if (menu.matches(":popover-open")) items[0].focus(); else menu.showPopover({ source: trigger }); } });
  menu.addEventListener("toggle", (event) => { const open = event.newState === "open"; trigger.setAttribute("aria-expanded", String(open)); if (open && keyed) items[0].focus(); });
  menu.addEventListener("keydown", (event) => { if (event.key === "Home" || event.key === "End") { event.preventDefault(); items.at(event.key === "Home" ? 0 : -1).focus(); } if (event.key === "Tab") menu.hidePopover(); });
  menu.addEventListener("click", (event) => { if (event.target.closest("button")) menu.hidePopover(); });
</script>
```

Fallback: without `'focusGroup' in HTMLElement.prototype`, add arrow keys and roles and skip checkable items. Without `'commandForElement' in HTMLButtonElement.prototype`, use `popovertarget` and track pointer opens. Without `@supports (position-area: block-end)`, place from script with fixed position. Without `:has()`, add a class. Without `sign()`, use `clamp()` with a large multiplier. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`; it cannot fully emulate the top layer, so gate properties that make a containing block.

Support: `focusgroup` limited (Chrome 150, Edge 150). Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). Invoker commands since 2025-12-12 (Chrome 135, Edge 135, Firefox 144, Safari 26.2). `position-area` since 2026-01-13 (Chrome 129, Edge 129, Firefox 147, Safari 26); full anchor positioning limited (Chrome 157, Edge 157, Safari 27). `ToggleEvent.source` since 2026-05-11 (Chrome 140, Edge 140, Firefox 145, Safari 26.5). `sign()` since 2025-06-26. `:has()` widely available since 2023-12-19.

See also: ui-components/app-menu-bar, ui-components/context-menu, ui-components/toolbar, ui-components/navbar, ui-atoms/anchored-panel.

## ui-components/navbar

Use when: you build site navigation that collapses when links do not fit.

Rules:
1. Use 1 `nav` and 1 list, collapsed by default, so it works without script. It is not a menu: no focusgroup, menu roles or arrow keys.
2. Collapse by measurement, not by a breakpoint, because text length varies. Show the row inline, compare scroll width with client width, then set a class. Keep row items from shrinking.
3. Remove the popover attribute in the inline layout and add it in the collapsed one with `setAttribute`, not the property. Reopen a menu that was open. Switch off transitions during measurement, or sizes are wrong.
4. Observe header and list. While collapsed, measure only when the header grows, to prevent a loop.
5. Put each popover directly after its trigger, for focus order. Limit the open menu to 24rem or 80dvw and to the viewport height.
6. Open nested links with a button with `aria-expanded`, not `details`. Wide: popover. Narrow: `hidden` toggled by a click and set from script, so links show without it.
7. Hover can open a wide submenu on hover devices, not on keyboard focus. A click pins it. Close when focus leaves the item. Bridge the gap, or the pointer loses it. Set height auto for Safari.
8. Do not add outside-click, Escape or focus-restore handlers, because popover has them.
9. Mark the current page with `aria-current="page"` and a 3:1 cue that is not only color.
10. Animate only opacity and translate under allowed motion, and adapt borders in forced colors, so the layout does not shift.

Example:
```html
<header class="site"><a href="/">Acme</a><nav aria-label="Main">
  <button type="button" popovertarget="links" aria-controls="links">Menu</button>
  <ul id="links" popover="auto"><li><a href="/" aria-current="page">Home</a></li><li><a href="/shop">Shop</a></li></ul>
</nav></header>
<style>
  .site { display: flex; justify-content: space-between; anchor-name: --site; } .site > * { flex: none; }
  .inline #links { display: flex; gap: 1rem; } .inline #links li { flex: none; white-space: nowrap; } .inline button { display: none; }
  #links[popover] { position-anchor: --site; inset: 4rem 0 auto auto; inset-block-start: anchor(end); margin: 0; inline-size: min(24rem, 80dvw); max-block-size: 80dvh; overflow: auto; }
</style>
<script>
  const header = document.querySelector(".site"), list = document.querySelector("#links"); let width = 0;
  const sync = () => {
    const grew = header.clientWidth > width, inline = header.classList.contains("inline"), open = !inline && list.matches(":popover-open");
    width = header.clientWidth; if (!inline && !grew) return;
    header.classList.add("inline"); list.removeAttribute("popover");
    if (header.scrollWidth <= header.clientWidth) return;
    header.classList.remove("inline"); list.setAttribute("popover", "auto"); if (open) list.showPopover();
  };
  const observer = new ResizeObserver(sync); observer.observe(header); observer.observe(list);
</script>
```

Fallback: without `anchor()`, an absolute block-start value before it gives a fixed offset. Without `@supports (position-area: block-end)`, set coordinates in the toggle handler. Gate a slide-down with `@supports (interpolate-size: allow-keywords)`. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`.

Support: `anchor()` newly available since 2026-01-13 (Chrome 125, Firefox 147, Safari 26). `@starting-style` since 2024-08-06 (Chrome 117, Firefox 129, Safari 17.5). `transition-behavior` since 2024-08-06. `interpolate-size` limited. `content-visibility` since 2025-09-15. Popover since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3).

See also: ui-components/menu, ui-components/navigation-drawer, ui-components/breadcrumbs.

## ui-components/navigation-drawer

Use when: a panel slides from the edge and the user can swipe it closed.

Rules:
1. Use a modal dialog if it is only a drawer. If it is also a sidebar, use a manual popover with `role="dialog"`, and remove the role as a sidebar. Set the role from the layout query, so it is true.
2. Inside, use a horizontal scroller with 2 snap stops: the sheet and a viewport-width spacer. The sheet is min(20em, 80dvw, 100dvw minus 24px), so a strip of page shows.
3. Contain overscroll, use `100svh` for the sheet to avoid a jump, and smooth scroll only under allowed motion. The scroller settles open or closed.
4. Give the spacer the initial scroll target, so it opens off-screen. Open: show, then scroll to 0. Close: scroll to the spacer and do not close yet, so the slide shows.
5. Use an `IntersectionObserver` on the sheet as the truth, with 2 thresholds and only the last entry. Close the dialog when the sheet is gone, because a swipe sends no click.
6. Drive a registered backdrop number with a scroll timeline in `@supports`, or the backdrop stays opaque.
7. Give it a name, a close button with `autofocus`, and `aria-expanded` on the trigger, so users can find and leave it.
8. Close on a click outside the sheet. Do not use `closedby="any"`, because the dialog fills the viewport. On `cancel`, prevent and slide; repeated Escape can skip it.
9. Popover variant: make the page inert, set `aria-modal`, return focus, and handle Escape in a document keydown, because it has no modal behavior.

Example:
```html
<button type="button" id="open" aria-expanded="false">Menu</button>
<dialog id="drawer" aria-label="Site menu"><div class="slide"><nav class="sheet"><button type="button" autofocus>Close</button> <a href="/">Home</a></nav><div class="rest"></div></div></dialog>
<style>
  #drawer { inset: 0; margin: 0; padding: 0; border: 0; inline-size: 100%; max-inline-size: none; block-size: 100svh; max-block-size: none; background: none; }
  .slide { display: grid; grid-template-columns: min(20em, 80dvw, 100dvw - 24px) 100%; block-size: 100%; overflow-x: auto; overscroll-behavior: contain; scroll-snap-type: x mandatory; }
  .sheet { block-size: 100svh; background: Canvas; scroll-snap-align: start; } .rest { scroll-snap-align: start; scroll-initial-target: nearest; }
  @media (prefers-reduced-motion: no-preference) { .slide { scroll-behavior: smooth; } }
</style>
<script>
  const [open, drawer, slide, sheet] = ["#open", "#drawer", ".slide", ".sheet"].map((selector) => document.querySelector(selector));
  let shown = false; const close = () => slide.scrollTo({ left: sheet.offsetWidth });
  open.addEventListener("click", () => { drawer.showModal(); open.setAttribute("aria-expanded", "true"); slide.scrollTo({ left: 0 }); });
  drawer.addEventListener("click", ({ target }) => { if (!target.closest(".sheet") || target.closest("button")) close(); });
  drawer.addEventListener("cancel", (event) => { event.preventDefault(); close(); });
  drawer.addEventListener("close", () => { shown = false; open.setAttribute("aria-expanded", "false"); });
  new IntersectionObserver((entries) => {
    const ratio = entries.at(-1).intersectionRatio;
    if (ratio > 0.5) shown = true; else if (ratio < 0.01 && shown) drawer.close();
  }, { root: slide, threshold: [0.01, 0.9] }).observe(sheet);
</script>
```

Fallback: without `@supports (animation-timeline: scroll())`, write the backdrop value on scroll. If `CSS.supports("scroll-initial-target", "nearest")` is false, jump to closed, then wait 2 frames before opening. Without `popover` in `HTMLElement.prototype` (popover variant), use a fixed element, z-index, sibling backdrop, class toggle and focus with no scroll.

Support: scroll snap since 2020-01-15. `IntersectionObserver` since 2019-03-25. Scroll-driven animations since 2026-10-27. `scroll-initial-target` limited (Chrome 133, Edge 133). `@property` since 2024-07-09. `inert` since 2023-04-11 (Chrome 102, Firefox 112, Safari 15.5).

See also: ui-components/dialog, ui-components/navbar, ui-atoms/pull-to-reveal.

## ui-components/app-tour

Use when: you introduce a new feature with a step next to it that stays open.

Rules:
1. Use a manual popover, so it stays until dismissed. Give it a heading, a label and a close or next button.
2. Tie it to the feature with a named anchor, so it follows the layout.
3. Put it in the DOM directly before the feature, so the next Tab reaches the feature. After dismissal, focus the feature control.
4. Write text that makes sense alone, not click here, because some users do not see the position.
5. Do not move focus on page load. Move focus and make main inert only for an onboarding step that the user asked for.
6. Keep it visible at 200% text size, with text spacing changes and in a 320 by 256px viewport (WCAG 1.4.4, 1.4.12, 1.4.10). Do not cover a focused control (2.4.11).

Example:
```html
<button type="button" id="start">Show new features</button>
<div id="step" popover="manual" role="dialog" aria-labelledby="step-title">
  <h2 id="step-title">Filters are new</h2>
  <p>The Filter button limits the list to open orders.</p>
  <button type="button" popovertarget="step" popovertargetaction="hide">Close</button>
</div>
<button type="button" id="filter">Filter</button>
<style>
  #filter { anchor-name: --filter; }
  @supports (position-area: block-end) { #step { inset: auto; margin: 0.5rem 0; max-block-size: 80dvh; overflow: auto; position-anchor: --filter; position-area: block-end; position-try-fallbacks: flip-block; } }
</style>
<script>
  const step = document.querySelector("#step");
  document.querySelector("#start").addEventListener("click", () => step.showPopover());
  step.addEventListener("toggle", (event) => { if (event.newState === "closed") document.querySelector("#filter").focus(); });
</script>
```

Fallback: without `@supports (position-area: block-end)` the step shows in the center, or load `@oddbird/css-anchor-positioning` with explicit names and `anchor()` insets. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`, match `:is(:popover-open, .\:popover-open)`, and hide popovers in `@supports not selector(:popover-open)` until it loads.

Support: Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). `position-area` since 2026-01-13 (Chrome 129, Edge 129, Firefox 147, Safari 26); full anchor positioning limited (Chrome 157, Edge 157, Safari 27).

See also: ui-components/dialog, ui-components/toast, ui-atoms/anchored-panel.

## ui-components/toast

Use when: you show a short, non-critical message about a result or event.

Rules:
1. Use it rarely and for extra information only. Use inline banners or dialogs for urgent information, because a toast is easy to miss.
2. Prefer a toast that stays until dismissed. If it times out, pause while focus is in it and keep the information elsewhere, so slow readers lose nothing.
3. Use 1 constant container as a named region, so users can find it. Position each toast yourself, because the top layer ignores parent stacking.
4. Announce the visible text with `ariaNotify()`, not control names. If there are actions, add that actions are available.
5. Give a focusable close button and do not steal focus on show. On manual dismissal focus the next toast, else the earlier focus, so focus is not lost.
6. Do not show it with a focus change, in a modal dialog or behind an open modal; hold it until the modal closes, because it would not be reachable.
7. Do not put the only copy of an action in a toast; it goes away.
8. Keep it visible at 200% text, with text spacing and in 320 by 256px, or zoom users miss it.
9. Put the discrete transition in its own declaration, so an unknown keyword drops nothing else. Have a reduced-motion version. Optional: history list, settings, sound.
10. In a live region use polite, because an assertive one interrupts and the message is not urgent.

Example:
```html
<div id="toasts" role="region" aria-label="Notifications"></div>
<p id="live" aria-live="polite" style="position: absolute; clip-path: inset(50%)"></p>
<style>
  .toast { inset: auto 1rem 1rem auto; margin: 0; } .toast:has(~ .toast) { inset-block-end: 5rem; }
</style>
<script>
  const toasts = document.querySelector("#toasts"); let earlier;
  function toast(text) {
    const box = document.createElement("div"), words = document.createElement("p"), close = document.createElement("button");
    Object.assign(close, { type: "button", textContent: "Close" });
    words.textContent = text; box.className = "toast"; box.setAttribute("popover", "manual"); box.append(words, close); toasts.append(box);
    box.addEventListener("focusin", (event) => { if (event.relatedTarget && !toasts.contains(event.relatedTarget)) earlier = event.relatedTarget; });
    close.addEventListener("click", () => { const next = box.nextElementSibling?.querySelector("button") ?? earlier; box.remove(); next?.focus(); });
    box.showPopover();
    if (document.ariaNotify) document.ariaNotify(text); else document.querySelector("#live").textContent = text;
  }
</script>
```

Fallback: if `'ariaNotify' in Document.prototype` is false, use a live region that exists on load, with a short label that screen readers get. Without `sibling-index()`, use adjacent margins. Without `transition-behavior`, use a class animation by script. Without `popover` in `HTMLElement.prototype`, load `@oddbird/popover-polyfill`. If you use anchors, test `@supports (position-area: block-end)`.

Support: `ariaNotify()` newly available since 2026-09-14 (Chrome 141, Edge 141, Firefox 150, Safari 27). Popover since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). `position-area` since 2026-01-13 (Chrome 129, Edge 129, Firefox 147, Safari 26); full anchor positioning limited (Chrome 157, Edge 157, Safari 27).

See also: ui-components/app-tour, ui-components/copy-button.

## ui-components/progress-ring

Use when: you show known progress in a small square space.

Rules:
1. Use a labelled `progress` with a value, and put visible center text in an `aria-hidden` sibling, because the value is already announced.
2. If the text is not a plain percent, mirror it in `aria-valuetext`, so both say the same.
3. Hide the native parts and draw the ring as a conic gradient, clipped to the border area of a transparent border, so the center stays empty.
4. Register the value as a number so it animates. Use 0s as default and 0.4s under allowed motion.
5. In forced colors, opt out and use system colors, or the gradient goes away.
6. A rule can match the value 100 to change the fill. Do not put fallback text in the element; it is redundant.

Example:
```html
<div class="ring"><progress aria-label="Upload" value="40" max="100"></progress><span aria-hidden="true">40%</span></div>
<style>
  @property --value { syntax: "<number>"; inherits: true; initial-value: 0; }
  .ring { display: inline-grid; place-items: center; } .ring > * { grid-area: 1 / 1; }
  .ring progress {
    --value: attr(value type(<number>)); --fill: #0b5cad; --rest: #c9d1da; transition: --value 0s;
    appearance: none; inline-size: 4rem; block-size: 4rem; border: 0.5rem solid transparent; border-radius: 50%;
    background: conic-gradient(var(--fill) calc(var(--value) * 1%), var(--rest) 0) border-box; background-clip: border-area;
  }
  .ring ::-webkit-progress-bar { background: none; }
  .ring ::-webkit-progress-value { background: none; }
  .ring ::-moz-progress-bar { background: none; }
  .ring progress[value="100"] { --fill: #1a7f37; }
  @supports not (background-clip: border-area) { .ring progress { background-clip: border-box; mask: radial-gradient(closest-side, #0000 calc(100% - 0.5rem), #000 0); } }
  @media (prefers-reduced-motion: no-preference) { .ring progress { transition-duration: 0.4s; } }
  @media (forced-colors: active) { .ring progress { forced-color-adjust: none; --fill: Highlight; --rest: GrayText; } }
</style>
```

Fallback: without `@property`, the ring jumps. In `@supports not (background-clip: border-area)`, mask the center. If `CSS.supports("width: attr(x type(<length>))")` is false, a `MutationObserver` on `value` sets the property.

Support: `@property` since 2024-07-09. `border-area` limited (Chrome 150, Edge 150, Safari 18.2). Typed `attr()` limited (Chrome 133, Edge 133, Firefox 155).

See also: ui-components/spinner, ui-components/progress.

## ui-components/progress

Use when: you show progress of a task in a bar.

Rules:
1. Use a labelled native element and omit `value` for unknown progress. Use a ring for square space and a spinner for most unknown waits, because a bar suggests a length.
2. For light styling use accent color, inline size, vertical writing mode and paint effects. Radius, background or border turns off native style, so then style all of it.
3. For custom style set `appearance: none`, a plain border and clip overflow, and style the track on the element. The bar must not inherit its `border-radius`, or the fill end looks wrong.
4. Write vendor parts in separate rules, because 1 unknown part drops a grouped rule.
5. Route states through custom properties on the element, so the vendor rules stay single.
6. Indeterminate: size the fill in the keyframes and move it with translate in `cqi`. Margins break in right-to-left; reverse the animation there. Do not use scale for length; it distorts the fill.
7. Slow the animation from 1.5s (30% segment) to 10s for reduced motion. Do not remove it, because the fill goes to 0 width.
8. Do not focus the bar or put text in it. Announce completion in a status region. Avoid `aria-busy` on an unnamed element. Check contrast.

Example:
```html
<label for="up">Upload</label> <progress id="up" max="100" value="30"></progress>
<style>
  #up { appearance: none; inline-size: 16rem; block-size: 0.75rem; border: 1px solid #595f69; overflow: clip; background: #e6eaee; container-type: inline-size; --move: none; --way: normal; }
  #up:dir(rtl) { --way: reverse; }
  #up:indeterminate { --move: slide 1.5s linear infinite var(--way); }
  #up::-webkit-progress-bar { background: none; }
  #up::-webkit-progress-value { background: #0b5cad; animation: var(--move); }
  #up::-moz-progress-bar { background: #0b5cad; animation: var(--move); }
  @keyframes slide { from { inline-size: 30%; translate: -30cqi; } to { inline-size: 30%; translate: 100cqi; } }
  @media (prefers-reduced-motion: reduce) { #up:indeterminate { --move: slide 10s linear infinite var(--way); } }
</style>
```

Fallback: without `@supports (accent-color: auto)`, use the custom styling. `revert-rule` without support is harmless.

Support: `accent-color` limited (Chrome 93, Firefox 92, Safari 26.2). `revert-rule` newly available since 2026-09-14 (Chrome 148, Firefox 150, Safari 27).

See also: ui-components/progress-ring, ui-components/spinner, ui-atoms/scroll-progress.

## ui-components/scrollspy

Use when: a table of contents must mark the section in view.

Rules:
1. Use fragment links whose targets have unique ids, so links work without any feature.
2. Put `scroll-target-group: auto` on the container of the links and style `:target-current`, so the browser tracks the section.
3. Mirror the state in `aria-current` on load and after scroll ends, because the CSS state is not exposed.
4. Give each section `tabindex="-1"`, so focus moves there. A scroller that is not the body needs `tabindex="0"`, a name and a role.
5. Do not use color alone, and give sections enough height to become current.

Example:
```html
<nav class="toc" aria-label="On this page"><a href="#setup">Setup</a> <a href="#usage">Usage</a></nav>
<main><section id="setup" tabindex="-1"><h2>Setup</h2></section><section id="usage" tabindex="-1"><h2>Usage</h2></section></main>
<style>
  .toc { scroll-target-group: auto; }
  .toc a:target-current { font-weight: 700; border-inline-start: 4px solid; }
  main section { min-block-size: 80vh; }
</style>
<script>
  const links = [...document.querySelectorAll(".toc a")];
  const sync = () => links.forEach((link) => {
    if (link.matches(":target-current")) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  });
  if (CSS.supports("selector(:target-current)")) {
    sync();
    document.addEventListener("scrollend", () => requestAnimationFrame(() => requestAnimationFrame(sync)));
  }
</script>
```

Fallback: if `CSS.supports("selector(:target-current)")` is false, observe sections with an `IntersectionObserver` and a root margin of -50% top and bottom, and toggle a class and `aria-current`. Combine class and pseudo-class in `:is()`, so 1 unknown selector does not drop the rule.

Support: limited. Chrome 140 (2025-09), Edge 140. Not in Firefox or Safari.

See also: ui-components/breadcrumbs, ui-atoms/scroll-progress.

## ui-components/stack-drill-down

Use when: links push full views on top of each other with a swipe-back gesture.

Rules:
1. Make the stack a horizontal grid with 1 full-width snap stop per view. Views are direct children with an inner content element, so snap and effects do not mix.
2. Use a single active-view handler for swipe, click, programmatic scroll and back, so state has 1 owner. It sets `inert` on the others, removes views past the active one, updates the title, names the back button, restores focus and syncs history.
3. Drill down: push a history state with a depth, cut forward entries, append the view, scroll 1 width.
4. Keep a map from depth to path and view, because the History API does not expose other entries. Rebuild pruned views on demand, and keep a saved focus in a weak map.
5. Do not push state in `popstate`, or back never ends.
6. Back on a deep link must not leave the app: add a root entry, insert the root on the left and compensate scroll.
7. Use `auto` scroll for single steps back and instant for forward pops and jumps of more than 1. Set smooth only under allowed motion.
8. Put transforms on the inner element, not on the snap target, because they move the snap area. Animate only the exit phase with `view(inline)`, plus a shadow for deeper views, in `@supports`.
9. Give each view except root a back button, use real links and keep modified clicks native. Focus with no scroll; root content has `tabindex="-1"`.
10. Set titles as text, not markup, for safety. Initial load builds 1 view, root or deep link, with instant scroll.

Example:
```html
<div class="stack"></div>
<style>.stack { display: grid; grid-auto-flow: column; grid-auto-columns: 100%; block-size: 100dvh; overflow-x: auto; overscroll-behavior-x: none; scroll-snap-type: x mandatory; } .stack > * { scroll-snap-align: start; scroll-snap-stop: always; overflow-y: auto; }</style>
<script>
  const stack = document.querySelector(".stack"), titles = new Map();
  const go = (depth, behavior = "auto") => stack.scrollTo({ left: depth * stack.clientWidth, behavior });
  function add(title) {
    const view = document.createElement("section"), inner = view.appendChild(document.createElement("div")), heading = document.createElement("h1"), back = document.createElement("button");
    heading.textContent = title; inner.tabIndex = -1;
    Object.assign(back, { type: "button", textContent: `Back to ${titles.get(stack.children.length - 1)}`, onclick: () => history.back() });
    inner.append(...(stack.children.length ? [back, heading] : [heading])); titles.set(stack.children.length, title); stack.append(view);
  }
  function drill(url, title) { const depth = stack.children.length; history.pushState({ depth }, "", url); add(title); go(depth); }
  function activate(view) {
    const views = [...stack.children], depth = views.indexOf(view), from = history.state?.depth ?? 0;
    views.forEach((item, i) => { if (i > depth) item.remove(); else item.inert = i !== depth; });
    document.title = titles.get(depth); if (from > depth) history.go(depth - from); view.firstElementChild.focus({ preventScroll: true });
  }
  stack.addEventListener("scrollsnapchange", (event) => activate(event.snapTargetInline)); add("Inbox"); history.replaceState({ depth: 0 }, "");
  addEventListener("popstate", ({ state }) => { const depth = state?.depth ?? 0, forward = depth >= stack.children.length; while (stack.children.length <= depth) add(titles.get(stack.children.length)); go(depth, forward ? "instant" : "auto"); });
</script>
```

Fallback: if `'onscrollsnapchange' in Element.prototype` is false, observe each view with an `IntersectionObserver` at threshold 1 and call the same handler, with a `MutationObserver` to attach. Without `@supports (animation-timeline: view(inline))`, views cut; a scroll listener is optional.

Support: scroll snap since 2020-01-15. `IntersectionObserver` since 2019-03-25. `inert` since 2023-04-11. Snap events limited (Chrome 129, Edge 129). Scroll-driven animations since 2026-10-27.

See also: ui-components/navigation-drawer, ui-components/carousel.

## ui-components/tabs

Use when: a page shows 1 of several panels for the same view.

Rules:
1. Do not use it for page navigation, which is links. Use real buttons of type button.
2. Put `focusgroup="tablist nomemory"` on the list, which gets its roles from it, and name the list. Do not add `aria-controls`; support is poor.
3. Render the selected tab and hidden panels in markup, so it works early. A panel without focusable content gets `tabindex="0"` only while visible. Use `hidden="until-found"` and sync on `beforematch`.
4. Let selection follow focus. Use activation if a panel is slow, changes URL or layout, or has side effects. Focus must land on the selected tab, so move `focusgroupstart`.
5. Style from `aria-selected`, with a cue that is not only color, does not change size, and is a border on a pseudo-element, because forced colors remove shadow and background.
6. Do not put padding, border or background on the panel itself. Put panels in 1 grid cell, or avoid gaps, so the height does not jump.
7. Keep tabs on 1 row and scroll by default and on touch, with a fade at edges, hidden scrollbar and scroll padding.
8. Overflow menu: a named icon button outside the list. Detect by observer at threshold 1, hide overflowed tabs with `visibility: hidden`, and keep the selected tab shown by hiding earlier tabs, closest first. Focus the tab before closing the menu.
9. Shrink inactive user-made tabs; the selected one keeps max-content width. Transition `min-inline-size`, not `flex-shrink`. Reveal full text on hover.

Example:
```html
<div class="tabs" focusgroup="tablist nomemory" aria-label="Account">
  <button type="button" id="t1" aria-selected="true" focusgroupstart data-panel="p1">Profile</button>
  <button type="button" id="t2" aria-selected="false" data-panel="p2">Billing</button>
</div>
<div id="p1" role="tabpanel" aria-labelledby="t1" tabindex="0">Profile text</div>
<div id="p2" role="tabpanel" aria-labelledby="t2" hidden="until-found">Billing text</div>
<style>.tabs button { position: relative; } .tabs [aria-selected="true"]::after { content: ""; position: absolute; inset: auto 0 0; border-block-end: 3px solid; }</style>
<script>
  const list = document.querySelector(".tabs"), tabs = [...list.children], panelOf = (tab) => document.getElementById(tab.dataset.panel);
  const select = (chosen) => tabs.forEach((tab) => {
    const on = tab === chosen, panel = panelOf(tab);
    tab.setAttribute("aria-selected", String(on)); tab.toggleAttribute("focusgroupstart", on);
    if (on) { panel.removeAttribute("hidden"); panel.tabIndex = 0; } else { panel.setAttribute("hidden", "until-found"); panel.removeAttribute("tabindex"); }
  });
  for (const type of ["focusin", "click"]) list.addEventListener(type, ({ target }) => { if (target.closest("button")) select(target.closest("button")); });
  tabs.forEach((tab) => panelOf(tab).addEventListener("beforematch", () => select(tab)));
</script>
```

Fallback: load `@microsoft/focusgroup-polyfill` only if `'focusGroup' in HTMLElement.prototype` is false. `until-found` is not polyfilled; it acts as hidden. Show edge fades in script or as in ui-atoms/scroll-hints. `interpolate-size` is an enhancement.

Support: `focusgroup` limited (Chrome 150, Edge 150; not in Firefox or Safari). `until-found` limited (Chrome 102, Edge 102, Firefox 148). `interpolate-size` limited (Chrome 129, Edge 129). Scroll-driven animations since 2026-10-27.

See also: ui-components/accordion, ui-atoms/scroll-hints, ui-atoms/single-line-overflow, ui-components/menu.

## ui-components/toolbar

Use when: a set of controls acts on an editor, canvas or preview.

Rules:
1. Let each control operate on other content, because site links and menus are other patterns.
2. Name the container and the groups, and give separators an orientation, so the structure is announced. Hide a lone separator by opacity.
3. Use buttons of type button, with a label on icon-only ones. Toggles use `aria-pressed` and keep their label, or the state reads twice; actions do not use it. For 1 of a set, script keeps exactly 1 true.
4. Use `aria-disabled` so the control stays reachable, and ignore clicks while it is set.
5. Announce the result, including failure, in a status region outside the toolbar, unless the user already sees or hears it.
6. Use the focusgroup for 1 tab stop, and no other roving system, because 2 would fight.
7. Vertical: `aria-orientation="vertical"`, `focusgroup="toolbar wrap block"`, column layout, horizontal separators and tooltips beside, so keys match the look.
8. Buttons at least 24 by 24px, larger for coarse pointers, with visible focus. Style toggles from the attribute with a 3:1 cue. Use system colors and borders in forced colors.
9. Use `title` as the baseline tooltip. Upgrade to a hint popover only if interest invokers and anchor positioning both work, off the stacking axis. For its ARIA: a repeated name adds nothing; extra text uses `role="tooltip"` with `aria-describedby`.
10. Put the overflow menu last, open it on activation only, and announce results about 500ms after focus returns, so focus speech does not cover them.
11. On touch, prefer a scrolling toolbar with edge hints, because a swipe is easier.

Example:
```html
<div class="bar" role="toolbar" aria-label="Text tools" focusgroup="toolbar wrap">
  <div role="group" aria-label="Style"><button type="button" aria-pressed="false" title="Bold" aria-label="Bold">B</button></div>
  <div role="separator" aria-orientation="vertical"></div>
  <div role="group" aria-label="History"><button type="button" id="undo" aria-disabled="true">Undo</button></div>
</div>
<p role="status" id="result"></p>
<style>
  .bar { display: flex; } .bar button { min-inline-size: 24px; min-block-size: 24px; }
  .bar [aria-pressed="true"] { outline: 2px solid; } .bar button:focus-visible { outline: 3px dashed; }
</style>
<script>
  document.querySelector(".bar").addEventListener("click", ({ target }) => {
    const button = target.closest("button");
    if (!button || button.ariaDisabled === "true") return;
    if (button.ariaPressed) button.ariaPressed = String(button.ariaPressed !== "true");
    if (button.id === "undo") document.querySelector("#result").textContent = "Last change undone";
  });
</script>
```

Fallback: if `'focusGroup' in HTMLElement.prototype` is false, add a roving tabindex that follows orientation and direction. Without interest invokers keep `title`; do not load the polyfill here. Without `@supports (position-area: block-end)`, set menu coordinates on toggle, clamp and flip.

Support: `focusgroup` limited (Chrome 150, Edge 150; not in Firefox or Safari). Popover newly available since 2025-01-27 (Chrome 116, Edge 116, Firefox 125, Safari 17, Safari iOS 18.3). Full anchor positioning limited (Chrome 157, Edge 157, Safari 27). Interest invokers limited (Chrome 149, Edge 149). Hint limited (Chrome 151, Edge 151, Firefox 153). `writeText` since 2020-03-24.

See also: ui-components/menu, ui-components/app-menu-bar, ui-components/hovercard, ui-atoms/icons.
