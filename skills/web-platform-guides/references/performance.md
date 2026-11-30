# Performance guides

## performance/overview

Use when: you plan or review the load speed and the responsiveness of a whole page.
Rules:
1. Inline the CSS of the first viewport in `<head>` and load the rest without blocking, so the first paint waits for no file. Set `media` on stylesheets for print or some widths only.
2. Use `defer` for scripts that need the DOM or another script, and `async` for independent ones, because a plain script stops the parser. Module scripts defer by default.
3. Avoid CSS `@import`, because each one adds a serial request. Remove unused CSS and JS in the build.
4. Choose hints by certainty: `preconnect` for an important origin, `dns-prefetch` for a minor one, `preload` for a late-found asset of this page, `prefetch` for the next page.
5. Put the LCP image in the first HTML as `<img>`, with a preload as second choice, and `fetchpriority="high"` on both. A hero built by client JS costs 3 serial requests first.
6. Never lazy-load the LCP image, and give high priority to few resources, because priority is relative. Use `fetchpriority="low"` for large loaded images that are hidden at first, and `loading="lazy"` for media and iframes far below.
7. Sort work by duration to protect INP: under 50 ms run it, 50 to 250 ms split it, over 250 ms move it to a worker.
8. Prefer `scheduler.yield()` over `setTimeout(0)`, because the continuation goes to the front of the queue.
9. Paint feedback before heavy work, throttle `scroll`, `resize` and fast `input` handlers, and read the DOM before you write it, to avoid forced layout. Do not poll heavily with `setInterval`.
10. Load third parties with `defer` near the end of the page. Self-host a critical one, to control its cache and save a DNS lookup.
11. Use `content-visibility: auto` only below the first viewport of large pages, always with `contain-intrinsic-size` in font-relative units, or the scrollbar jumps. Its content stays available to assistive technology, so add `aria-hidden` only for content that must be hidden.
12. Put `contain: layout style paint` on isolated widgets to limit the work of a change. Set `will-change` only during an interaction, because it holds GPU memory.
13. Offer AVIF or JPEG XL, then WebP, then JPEG or PNG. Set dimensions against layout shift, and pair `srcset` with `sizes`, or the browser assumes `100vw`.
14. In a service worker use cache-first for versioned assets, network-first for HTML, stale-while-revalidate for slightly old API data. Limit count and age, do not cache POST, and never serve opaque responses cache-first, because they can hide errors.
15. Change asset versions at each release. Keep `Cache-Control: no-store` for private data, because it can block the back/forward cache. Use `no-cache` or `max-age=0` for freshness.
16. Preload only subset fonts of the first viewport, with `crossorigin`. Add no `fetchpriority`, because fonts are already high.
17. Give video its size, `poster`, WebM before MP4, and captions. Use `preload="none"` when it is not critical, preload an LCP poster with high priority, and do not autoplay large files.
18. Split code by route with `import()` and keep vendor code in its own chunk, so each page loads less and caches longer.

Example:

```html
<link rel="preload" href="/rest.css" as="style" onload="this.onload=null;this.rel='stylesheet'">
<noscript><link rel="stylesheet" href="/rest.css"></noscript>
<script src="/app.js" defer></script>
<img src="/hero.jpg" alt="Harbor at dawn" width="1200" height="600" fetchpriority="high">
```
Fallback: test `'scheduler' in window && 'yield' in scheduler`, else await a promise around `setTimeout(0)`. Unknown attributes are ignored. Async CSS needs the `<noscript>` link.
Support: no value for this overview, as of 2026-11. See the single guides.
See also: `performance/optimize-image-priority`, `performance/break-up-long-tasks`, `performance/defer-rendering-heavy-content`, `performance/lazy-load-video-and-audio`, `performance/optimize-preload-priority`, `performance/optimize-script-priority`

## performance/batch-analytics-events

Use when: you send near-real-time analytics and want few requests.
Rules:
1. Call `fetchLater()` at the first event with `activateAfter` as the batch window in ms, for example 10 000, so the batch leaves in time.
2. For each new event, abort the pending request and schedule 1 request with the full queue, because a scheduled body cannot change.
3. If `activated` is true, empty the queue before you add the event, because that batch is sent.
4. Limit the queue, for example to 100 events, because the quota is about 64 KB for each origin. At the limit, keep the pending batch and start a new one; do not abort it, or its events are lost.
5. Wrap the call in `try`/`catch`, because a quota error throws.
6. Do not use a `ReadableStream` body, because it is an error.
7. Add no unload handler. The browser sends the pending request when the user leaves.

Example:

```js
let queue = [];
let result = null;
let controller = null;

export function track(event) {
  if (result?.activated || queue.length >= 100) {
    queue = [];
    controller = null;
  }
  queue.push(event);
  controller?.abort();
  controller = new AbortController();
  try {
    result = fetchLater('/analytics', {
      method: 'POST',
      body: JSON.stringify(queue),
      signal: controller.signal,
      activateAfter: 10000,
    });
  } catch (error) {
    console.warn('analytics batch not scheduled', error);
  }
}
```
Fallback: test `'fetchLater' in globalThis`. If absent, define a function of the same shape: send with `fetch` and `keepalive: true` after `activateAfter` or on `visibilitychange` to hidden, whichever is first. If already hidden, send in `queueMicrotask()`. Stop on abort, and remove listener and timer after the send. `sendBeacon()` fits only a plain POST without custom headers.
Support: Limited as of 2026-11. Chrome 135, Edge 135 (2025-04). None: Firefox, Safari.
See also: `performance/full-session-analytics`, `performance/deprioritize-background-fetches`

## performance/break-up-long-tasks

Use when: a loop or computation on the main thread runs long and delays input.
Rules:
1. Set a deadline 50 ms ahead and compare the time after each item, because a task over 50 ms counts as long.
2. Past the deadline, await `scheduler.yield()` and set a new deadline, so that input runs between the parts.
3. Yield by time and not at each item, because each yield has a cost.
4. Do not use `scheduler.yield()` to order, delay or cancel other work, because it only splits the running task. Use `scheduler.postTask()` with a `TaskController` for that.
5. Also yield in a `postTask()` callback that passes 50 ms. The continuation keeps its priority and signal.

Example:

```js
const pause = () =>
  'scheduler' in window && 'yield' in window.scheduler
    ? window.scheduler.yield()
    : new Promise((resolve) => setTimeout(resolve, 0));

export async function processAll(items, work) {
  let deadline = performance.now() + 50;
  for (const item of items) {
    work(item);
    if (performance.now() >= deadline) {
      await pause();
      deadline = performance.now() + 50;
    }
  }
}
```
Fallback: test `'scheduler' in window && 'yield' in window.scheduler`, else resolve a promise in `setTimeout(0)`. Test `postTask` separately.
Support: Limited as of 2026-11. Chrome 129, Edge 129 (2024-09), Firefox 142 (2025-08). None: Safari.
See also: `performance/schedule-tasks-by-priority`

## performance/calculate-total-foreground-time

Use when: you measure how long a user really views a page.
Rules:
1. Read all `visibility-state` entries when you need the value, because event sums during the session miss the start state.
2. For each entry with `name` equal to `visible`, add the time to the `startTime` of the next entry, because the next entry ends the interval.
3. For the last entry, use `performance.now()` as the end, because the interval is still open.

Example:

```js
export function foregroundTime() {
  const entries = performance.getEntriesByType('visibility-state');
  if (entries.length === 0) return performance.now();
  return entries.reduce((total, entry, i) => {
    if (entry.name !== 'visible') return total;
    const end = entries[i + 1]?.startTime ?? performance.now();
    return total + (end - entry.startTime);
  }, 0);
}
```
Fallback: an empty list means no support. Return `performance.now()`, and label it an upper limit, because it includes background time.
Support: Limited as of 2026-11. Chrome 115, Edge 115 (2023-07). None: Firefox, Safari.
See also: `performance/detect-initial-visibility-state`

## performance/conditional-async-dependencies

Use when: a module must load a polyfill or heavy library only if necessary, before its consumers run.
Rules:
1. Put the feature test and the awaited `import()` in 1 loader module, because importers of it wait until it is ready.
2. Test an HTML property on `HTMLElement.prototype`, because it is not on `window` or `window.document`.
3. Do not list loader and app as 2 sibling static imports, because siblings do not wait for each other.
4. Import the loader from 1 module only, because Safari 15 to 26.6 fails when several import it at the same time.
5. If the entry module holds the app code, import the loader statically at its top. If it delegates, await the loader import, then await the app import, so the order is fixed.

Example:

```js
if (!('popover' in HTMLElement.prototype)) {
  await import('./popover-polyfill.js');
}
```

Entry module that delegates to the app:

```js
await import('./loader.js');
await import('./app.js');
```
Fallback: with a single entry point, Safari 15 to 26.6 is safe. For browsers older than 2021, which have no top-level `await`, use an async function or a promise chain around `import()`.
Support: Baseline Newly available since 2026-09-14 (full conformance), as of 2026-11. Chrome 89, Edge 89 (2021-03), Firefox 89 (2021-06), Safari 27 (2026-09). Safari 15 is partial.
See also: `performance/overview`

## performance/defer-rendering-heavy-content

Use when: a page has much content out of view that slows the first render.
Rules:
1. Select by need: `content-visibility: auto` below the fold, `content-visibility: hidden` for a fast toggle, `hidden="until-found"` for hidden text that find-in-page must reach.
2. Use `auto` on large self-contained blocks with a deep DOM. Never use it in the first viewport, because it delays that content.
3. Always pair `auto` with `contain-intrinsic-size`, because a skipped block otherwise has no height and the scrollbar jumps.
4. Put the keyword `auto` and then a length in the size, so the browser uses the length first and the last real size later. `none` gives no placeholder on an axis.
5. Do not use `hidden` for content that must stay discoverable, because it leaves the accessibility tree and find-in-page.
6. Test keyboard order across skipped blocks, because some assistive technology can miss them.

Example:

```css
.section-below-fold {
  content-visibility: auto;
  contain-intrinsic-size: none auto 60lh;
}

.view {
  display: none;
}

.view.is-active {
  display: block;
}

@supports (content-visibility: hidden) {
  .view {
    display: block;
    content-visibility: hidden;
  }
  .view.is-active {
    content-visibility: visible;
  }
}
```
Fallback: `auto` needs none. For `hidden`, the default is `display: none`, and `@supports (content-visibility: hidden)` replaces it.
Support: Baseline Newly available since 2025-09-15, as of 2026-11. Chrome 108 (2022-11), Edge 108 (2022-12), Firefox 130 (2024-09), Safari 26 (2025-09).
See also: `performance/efficient-background-processing`, `performance/faster-spa-view-transitions`, `performance/interactions-in-complex-layouts`, `ui-behaviors/search-hidden-content`

## performance/defer-work-until-scroll-ends

Use when: scroll handlers do heavy work and frames drop.
Rules:
1. Keep only light feedback in `scroll`, and do fetches, layout work and beacons in `scrollend`, so that frames stay free.
2. Prefer `scrollend` over a debounced `scroll`, because a timer can fire while the user still scrolls.
3. Expect `scrollend` only at rest: animations are done and the touch is released.
4. Listen on the scroll container or the document. Zoom and scroll of the visual viewport also fire it, so make the work safe to repeat.
5. For carousels, combine it with `scrollSnapChange` and `scrollSnapChanging`, to know the snapped item.

Example:

```js
export function onScrollRest(scroller, work) {
  scroller.addEventListener('scrollend', work);
  if ('onscrollend' in window) return;
  let timer;
  scroller.addEventListener(
    'scroll',
    () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        scroller.dispatchEvent(new CustomEvent('scrollend'));
      }, 100);
    },
    { passive: true },
  );
}
```
Fallback: test `'onscrollend' in window`. If absent, dispatch a synthetic `scrollend` 100 ms after the last `scroll`, with 1 timer for each scroller.
Support: Baseline Newly available since 2025-12-12, as of 2026-11. Chrome 114 (2023-05), Edge 114 (2023-06), Firefox 109 (2023-01), Safari 26.2 (2025-12).
See also: `performance/break-up-long-tasks`

## performance/deliver-optimized-decorative-images

Use when: a CSS background or mask image must fit the formats and pixel density of the device.
Rules:
1. List candidates from best to worst compression: AVIF, WebP, then JPEG or PNG, because order decides between supported formats.
2. Give each candidate `type()` and a resolution, because the 2 together let the browser skip files it cannot use.
3. Do not use it for the LCP image, because the preload scanner does not see CSS images. Use `<img>` or `<picture>`, or add a preload with `media`.

Example:

```css
.banner {
  background-image: url("/banner.jpg");
  background-image: image-set(
    url("/banner.avif") type("image/avif") 1x,
    url("/banner@2x.avif") type("image/avif") 2x,
    url("/banner.webp") type("image/webp") 1x,
    url("/banner@2x.webp") type("image/webp") 2x,
    url("/banner.jpg") type("image/jpeg") 1x,
    url("/banner@2x.jpg") type("image/jpeg") 2x
  );
}
```
Fallback: the plain `url()` declaration comes first, and old browsers drop the second one. Test with `@supports (background-image: image-set(url("a.png") 1x))` only if other rules depend on it.
Support: Baseline Widely available, Baseline since 2023-09-18, as of 2026-11. Chrome 113, Edge 113 (2023-05), Firefox 89 (2021-06), Safari 17 (2023-09).
See also: `performance/resolution-optimized-pseudo-elements`, `performance/optimize-preload-priority`

## performance/deprioritize-background-fetches

Use when: background requests compete with requests that the user waits for.
Rules:
1. Set `priority: 'low'` on analytics, logging, sync and speculative requests, so that they give way to visible work.
2. Do not set it on data that the current view needs, because the user waits for it.
3. Use the name `priority`. The old name `importance` does nothing.

Example:

```js
export async function openOrder(id) {
  const order = await fetch(`/api/orders/${encodeURIComponent(id)}`);
  fetch('/api/activity', {
    method: 'POST',
    body: JSON.stringify({ viewed: id }),
    priority: 'low',
  }).catch(() => {});
  return order.json();
}
```
Fallback: none is necessary. An unknown option is ignored, so no feature test applies.
Support: Baseline Newly available since 2024-10-29, as of 2026-11. Chrome 103, Edge 103 (2022-06), Firefox 132 (2024-10), Safari 17.2 (2023-12).
See also: `performance/optimize-script-priority`, `performance/batch-analytics-events`

## performance/detect-initial-visibility-state

Use when: you must remove page loads that started in a background tab from performance data.
Rules:
1. Read the first `visibility-state` entry. If its `name` is `hidden`, the page started in the background, so its paint times are not comparable.
2. Use the `startTime` of the first `hidden` entry as the first move to the background, because it is exact.
3. Do not rely only on `document.visibilityState` at script run time, because the user can bring the tab forward before the script runs.

Example:

```js
export function initialVisibility() {
  if ('VisibilityStateEntry' in window) {
    const entries = performance.getEntriesByType('visibility-state');
    const hidden = entries.find((entry) => entry.name === 'hidden');
    return {
      startedHidden: entries[0]?.name === 'hidden',
      firstHiddenTime: hidden?.startTime ?? Infinity,
      exact: true,
    };
  }
  const startedHidden = document.visibilityState === 'hidden';
  const state = { startedHidden, firstHiddenTime: startedHidden ? 0 : Infinity, exact: false };
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') {
      state.firstHiddenTime = Math.min(state.firstHiddenTime, performance.now());
    }
  });
  return state;
}
```
Fallback: test `'VisibilityStateEntry' in window`. The live property with a listener is not reliable for the initial state and its times are not exact. Do not use it when precision is necessary.
Support: Limited as of 2026-11. Chrome 115, Edge 115 (2023-07). None: Firefox, Safari.
See also: `performance/calculate-total-foreground-time`

## performance/efficient-background-processing

Use when: a canvas, WebGL or data feed component runs while the browser does not render it.
Rules:
1. Set `content-visibility: auto` and a placeholder size on the component, because the event comes from that property.
2. On `contentvisibilityautostatechange`, stop loops and feeds when `skipped` is true and start them when it is false, to save CPU and power.
3. Listen on the element itself, or on an ancestor with `capture: true`, because the event does not bubble in some browsers.
4. Use this event for render work, because it fires before the element shows. Use `IntersectionObserver` for logic about real visibility, such as lazy data.

Example:

```js
export function pauseOffscreen(element, start, stop) {
  element.style.contentVisibility = 'auto';
  element.style.containIntrinsicSize = 'auto 300px auto 200px';
  if ('contentVisibility' in document.documentElement.style) {
    element.addEventListener('contentvisibilityautostatechange', (event) => {
      if (event.skipped) stop();
      else start();
    });
    return;
  }
  const observer = new IntersectionObserver(
    ([entry]) => (entry.isIntersecting ? start() : stop()),
    { rootMargin: '200px' },
  );
  observer.observe(element);
}
```
Fallback: test `'contentVisibility' in document.documentElement.style`. Without it, use an `IntersectionObserver` with a margin of about 200 px, or accept that nothing pauses.
Support: Baseline Newly available since 2025-09-15, as of 2026-11. Chrome 108 (2022-11), Edge 108 (2022-12), Firefox 130 (2024-09), Safari 26 (2025-09).
See also: `performance/defer-rendering-heavy-content`

## performance/faster-spa-view-transitions

Use when: users switch between a few views of a single-page app and each switch renders again. It is about cached views, not the View Transition API.
Rules:
1. Give each inactive view `content-visibility: hidden`, because the browser keeps its render state and the return is fast.
2. Use it for a small fixed set of about 3 to 5 views, because it trades memory for CPU.
3. With many dynamic routes, evict the least recently used view and destroy it, to bound memory.
4. Take inactive views out of flow, because the property hides only contents and the box still paints and takes space.
5. Set `inert` and `aria-hidden="true"` on inactive views, so that focus and assistive technology skip them.
6. On the active view, remove both and move focus to it. Give it `tabindex="-1"`, so it can take focus.

Example:

```css
.view.is-inactive {
  position: absolute;
  inset-inline: 0;
  content-visibility: hidden;
}

@supports not (content-visibility: hidden) {
  .view.is-inactive {
    display: none;
  }
}
```

```js
export function showView(views, active) {
  for (const view of views) {
    const inactive = view !== active;
    view.classList.toggle('is-inactive', inactive);
    view.inert = inactive;
    if (inactive) view.setAttribute('aria-hidden', 'true');
    else view.removeAttribute('aria-hidden');
  }
  active.tabIndex = -1;
  active.focus();
}
```
Fallback: `@supports not (content-visibility: hidden)` sets `display: none` on inactive views.
Support: Baseline Newly available since 2025-09-15, as of 2026-11. Chrome 108 (2022-11), Edge 108 (2022-12), Firefox 130 (2024-09), Safari 26 (2025-09).
See also: `performance/defer-rendering-heavy-content`

## performance/flicker-free-client-side-ab-testing

Use when: a client script selects an experiment variant and users see the original first.
Rules:
1. Put the script in `<head>` with `blocking="render"`, because the attribute has no effect elsewhere.
2. Add `async` to an external script or `type="module"` to an inline one, so that the parser does not stop.
3. Give the script a budget, for example 100 ms of run time, and load tracking without the attribute, because the first paint waits for it.
4. Set a data attribute on `<html>` or `<body>` and style the variant in CSS, to avoid DOM edits while rendering is blocked.
5. Set the attribute on stylesheets that a script inserts. Stylesheets in `<head>` block already.
6. Do not use it on scripts that do not change the first paint, and do not add a page-hide snippet where it is supported, because both only add delay.
7. Measure FCP and LCP, because there is no developer timeout and a slow host blocks the paint.
8. Prefer variant selection on the server, because it has no render cost.

Example:

```html
<script src="/experiment.js" async blocking="render"></script>
<script>
  if (!Object.hasOwn(HTMLScriptElement.prototype, 'blocking')) {
    const root = document.documentElement;
    const show = () => root.classList.remove('is-waiting');
    root.classList.add('is-waiting');
    document.addEventListener('experiment-ready', show, { once: true });
    setTimeout(show, 4000);
  }
</script>
<style>
  .is-waiting { opacity: 0; }
  [data-variant="b"] .offer { order: -1; }
</style>
```
Fallback: test `Object.hasOwn(HTMLScriptElement.prototype, 'blocking')`. If absent, hide with a class and show again when the experiment is ready, after 4000 ms at most. In the example, `experiment.js` sets `data-variant` and dispatches its own `experiment-ready` event.
Support: Limited as of 2026-11. Chrome 105, Edge 105 (2022-09), Safari 18.2 (2024-12). None: Firefox.
See also: `performance/optimize-script-priority`

## performance/full-session-analytics

Use when: you measure data over the full visit and send it once at the end.
Rules:
1. Schedule the payload with `fetchLater()` as soon as data exists, so an early exit still sends it.
2. When data changes, abort and schedule the new full snapshot, for example each 10 s, because a scheduled body cannot change.
3. Add no page lifecycle listener in app code, because the browser sends the last snapshot when the user leaves.
4. Use it only if you need no response and no exact send time, because you get neither.
5. Keep the payload small and catch quota errors, because the quota is about 64 KB for each origin. Use no stream body.
6. Never send from `unload`, because it is not reliable on mobile and blocks the back/forward cache.

Example:

```js
const session = { id: crypto.randomUUID(), data: {} };
let controller;

export function queueSession(changes) {
  Object.assign(session.data, changes, { duration: performance.now() });
  controller?.abort();
  controller = new AbortController();
  try {
    fetchLater('/session', {
      method: 'POST',
      body: JSON.stringify(session),
      signal: controller.signal,
    });
  } catch (error) {
    console.warn('session not scheduled', error);
  }
}
```
Fallback: test `'fetchLater' in globalThis`. If absent, define a function of the same shape that sends on `visibilitychange` to hidden with `fetch` and `keepalive: true`, stops on abort and removes its listener. App code always calls `fetchLater()`.
Support: Limited as of 2026-11. Chrome 135, Edge 135 (2025-04). None: Firefox, Safari.
See also: `performance/batch-analytics-events`

## performance/identify-heavy-scripts

Use when: you must find which scripts use the most main thread time for real users.
Rules:
1. Observe `long-animation-frame` with `buffered: true`, to include frames before your script. An entry exists for a frame over 50 ms.
2. Group the script records of all entries by `sourceURL`, because many short runs of 1 script can be the problem.
3. Keep groups over a threshold, for example 100 ms in total, and sort by total time, so that the worst is first.
4. Send a summary in production, because raw entries are large.
5. Prefer this API over the self-profiling API, because its overhead is lower.

Example:

```js
const totals = new Map();

if (PerformanceObserver.supportedEntryTypes?.includes('long-animation-frame')) {
  const observer = new PerformanceObserver((list) => {
    for (const script of list.getEntries().flatMap((entry) => entry.scripts)) {
      const row = totals.get(script.sourceURL) ?? { count: 0, total: 0 };
      row.count += 1;
      row.total += script.duration;
      totals.set(script.sourceURL, row);
    }
  });
  observer.observe({ type: 'long-animation-frame', buffered: true });
}

export const heavyScripts = () =>
  [...totals].filter(([, row]) => row.total > 100).sort((a, b) => b[1].total - a[1].total);
```
Fallback: test `supportedEntryTypes` as above. Other browsers give no entries, but the fixes usually help them too.
Support: Limited as of 2026-11. Chrome 123, Edge 123 (2024-03). None: Firefox, Safari.
See also: `performance/identify-inp-causes`, `performance/break-up-long-tasks`

## performance/identify-inp-causes

Use when: INP is poor in the field and you must find the cause.
Rules:
1. Split INP first, because each part has its own fix: input delay (other work), processing duration (event handlers), presentation delay (style, layout, paint).
2. Find the longest script in the interaction: invoker type, URL, function, character position, and the part it overlaps, to know whom to fix.
3. Separate style from layout. High style time means costly selectors or wide invalidation. High layout time means costly geometry or forced synchronous layout.
4. Fix style with simpler selectors and smaller scope. Fix layout with reads before writes, a simpler DOM or containment.
5. Use script-level forced values for input delay and processing, and frame-level values summed over all frames for presentation delay, because they measure different work.
6. Use `web-vitals` (attribution build) or a monitoring tool, because INP from raw events is easy to get wrong.
7. Send the data to analytics, because a lab shows few cases.

Example:

```js
import { onINP } from 'web-vitals/attribution';

const sum = (frames, key) => frames.reduce((total, frame) => total + (frame[key] ?? 0), 0);

onINP(({ value, attribution }) => {
  const frames = attribution.longAnimationFrameEntries ?? [];
  navigator.sendBeacon('/inp', JSON.stringify({
    value,
    inputDelay: attribution.inputDelay,
    processing: attribution.processingDuration,
    presentation: attribution.presentationDelay,
    style: sum(frames, 'styleDuration'),
    layout: sum(frames, 'layoutDuration'),
    script: attribution.longestScript?.entry?.sourceURL,
  }));
});
```
Fallback: without Event Timing, INP has no value; test `PerformanceObserver.supportedEntryTypes.includes('event')`. Without separate values, use `forcedStyleAndLayoutDuration` and `totalStyleAndLayoutDuration`, or the end of paint (`paintTime`, else `startTime + duration`) minus `styleAndLayoutStart`.
Support: Event Timing: Baseline Newly available since 2025-12-12, as of 2026-11 (Chrome 76, Edge 79, Firefox 89, Safari 26.2). Long animation frames: Limited, Chrome 123, Edge 123 (2024-03).
See also: `performance/identify-heavy-scripts`, `performance/interaction-paint-timing`, `performance/interactions-in-complex-layouts`

## performance/improve-next-page-load-performance

Use when: a multi-page site must make the next navigation fast.
Rules:
1. Prefer document rules (`where`) over URL lists, because 1 rule works on all pages.
2. Start with `prefetch`. Move to `prerender` only as an explicit decision, because it uses more client and server resources and can run side effects.
3. Set `eagerness` by certainty: `immediate` at once, `eager` after a short hover, `moderate` after a longer hover, `conservative` at the start of a click.
4. Reserve high eagerness for a very likely next page, because browsers limit the count, to 2 for the non-eager levels.
5. Exclude URLs that change state, such as logout, add-to-cart and admin paths, with `href_matches` or `selector_matches`, because a speculative load can trigger them.
6. Take care with dynamic pages, because the content can be old. Static pages with an edge cache fit best.
7. Combine eager prefetch with moderate prerender for the same links, so the cheap step comes first.
8. Set `tag`, so the server can read it in `Sec-Speculation-Tags`.
9. Do not use it for single-page app navigations, because no document loads. Same-origin links are the usual case.

Example:

```html
<script type="speculationrules">
{
  "tag": "site-links",
  "prefetch": [{
    "where": { "and": [
      { "href_matches": "/*" },
      { "not": { "href_matches": "/logout" } },
      { "not": { "selector_matches": "[rel~=nofollow]" } }
    ] },
    "eagerness": "moderate"
  }]
}
</script>
```
Fallback: none is necessary, because an unknown script type is ignored. To test: `HTMLScriptElement.supports?.('speculationrules')`.
Support: Limited as of 2026-11. Chrome 109, Edge 109 (2023-01). None: Firefox, Safari.
See also: `performance/overview`

## performance/interaction-paint-timing

Use when: you measure content that paints after an interaction, or LCP of route changes in a single-page app.
Rules:
1. Use these 2 entry types because LCP stops at the first interaction and INP stops at the next frame. They follow the cause through `fetch`, `await` and timers.
2. Observe both with `buffered: true` after a test of `supportedEntryTypes`, so that early entries count.
3. Expect a soft navigation only if the user starts it (trusted event), the URL changes and new content paints.
4. On `soft-navigation`, finalize the previous route first, then take the candidate from `getLargestInteractionContentfulPaint()`, because paint can occur before the URL change.
5. Match later paints by `interactionId`, not `navigationId`, because early paints have the previous navigation id.
6. Report `duration`, not `presentationTime` alone, because the latter counts from the hard load.
7. Finalize when the page becomes hidden, because no later entry may come.
8. Do not read soft navigations with `getEntriesByType` in a long session, because the buffer holds the first 50 only.
9. For all Core Web Vitals of each route, use `web-vitals` 6.0.0 or later with `reportSoftNavs: true`.

Example:

```js
let [route, lcp] = [null, null];

function finalize() {
  if (route) console.info(route.name, route.navigationId, route.duration, lcp?.duration, lcp?.element, lcp?.size);
  [route, lcp] = [null, null];
}

const observe = (type, callback) => {
  if (!PerformanceObserver.supportedEntryTypes?.includes(type)) return;
  new PerformanceObserver((list) => list.getEntries().forEach(callback)).observe({ type, buffered: true });
};

observe('soft-navigation', (entry) => {
  finalize();
  route = entry;
  lcp = entry.getLargestInteractionContentfulPaint();
});
observe('interaction-contentful-paint', (entry) => {
  if (entry.interactionId === route?.interactionId) lcp = entry;
});
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') finalize();
});
```
Fallback: test `PerformanceObserver.supportedEntryTypes` and skip absent types. Keep the normal `largest-contentful-paint`, `event` and `layout-shift` observers in all browsers.
Support: Limited as of 2026-11. Chrome 151, Edge 151 (2026-07), both types. None: Firefox, Safari.
See also: `performance/identify-inp-causes`

## performance/interactions-in-complex-layouts

Use when: drag-and-drop or cell edits in a board or a large grid drop frames.
Rules:
1. Set `content-visibility: auto` on each self-contained column or region, because a change then stays inside it.
2. Expect no skipped work for visible regions. The gain there is layout, style and paint containment.
3. Set a placeholder size on both axes, for example 300 px by 800 px, because a skipped region otherwise collapses.
4. Keep the move code plain: append the item to the new column, because no special step is necessary.

Example:

```css
.board-column {
  content-visibility: auto;
  contain-intrinsic-size: 300px 800px;
}

@supports not (content-visibility: auto) {
  .board-column {
    contain: layout style paint;
  }
}
```
Fallback: `@supports not (content-visibility: auto)` sets `contain: layout style paint`.
Support: Baseline Newly available since 2025-09-15, as of 2026-11. Chrome 108 (2022-11), Edge 108 (2022-12), Firefox 130 (2024-09), Safari 26 (2025-09).
See also: `performance/defer-rendering-heavy-content`, `performance/identify-inp-causes`

## performance/lazy-load-video-and-audio

Use when: a page has video or audio below the first viewport.
Rules:
1. Set `loading="lazy"` only on media below the fold, never on an LCP video, because it delays the load. Omit it for eager.
2. Do not rely on `preload="none"` alone, because it does not defer `poster`. Lazy load defers `poster`, `preload` and `autoplay`.
3. Set integer `width` and `height` on video, because a box that does not meet the viewport never loads, and the sizes prevent layout shift.
4. Set `controls` on lazy audio, because without a box it never loads.
5. Use `preload="none"` if the user must press play, and `preload="metadata"` to show duration and first frame on approach.
6. Mute autoplay, add `playsinline`, and stop it under `prefers-reduced-motion: reduce`, also when the setting changes later, to respect the user.
7. Give audio that autoplays over 3 s a pause, stop or volume control (WCAG 1.4.2).
8. Do not wait for window `load`, because it ignores lazy media. Lazy load needs JavaScript enabled, as a privacy measure.

Example:

```html
<video controls width="640" height="360" loading="lazy" preload="metadata" poster="/tour.jpg">
  <source src="/tour.webm" type="video/webm">
  <source src="/tour.mp4" type="video/mp4">
  <track kind="captions" src="/tour.vtt" srclang="en" label="English" default>
</video>
<figure>
  <audio controls loading="lazy" preload="none" src="/talk.mp3"></audio>
  <figcaption>Opening talk</figcaption>
  <details><summary>Transcript</summary><p>Welcome to the workshop.</p></details>
</figure>
```
Fallback: accept eager loads by default. For a strict one, test `Object.hasOwn(HTMLMediaElement.prototype, 'loading')`. If false, keep `poster`, `preload` and sources in data attributes with `preload="none"`, restore them by `IntersectionObserver` (margin about 200 px), call `load()` and stop observing. Put the poster in a data attribute on the server, because a poster in the first HTML can load before the script runs.
Support: Limited as of 2026-11. Chrome 150 (2026-06), Edge 150 (2026-07). None: Firefox, Safari.
See also: `performance/overview`, `performance/optimize-image-priority`

## performance/optimize-image-priority

Use when: the LCP image loads late or hidden images take its bandwidth.
Rules:
1. Set `fetchpriority="high"` on the LCP image, on at most 1 or 2 images, because priority is relative.
2. Set `fetchpriority="low"` on images near the top that are hidden at first, such as later carousel slides, so they give way. Lazy load is permitted with it.
3. Use only `loading="lazy"` on normal images below the fold, because low priority there slows the image when the user arrives.
4. Never lazy-load the LCP image or combine high priority with lazy load, because the two conflict.
5. Omit the attribute for normal priority, because `auto` adds nothing.
6. Remove `importance` and `loading="auto"`, because they are obsolete and do nothing.

Example:

```html
<img src="/hero.jpg" alt="Workshop floor" width="1200" height="600" fetchpriority="high">
<div class="carousel">
  <img src="/slide-1.jpg" alt="Lathe" width="600" height="400">
  <img src="/slide-2.jpg" alt="Press" width="600" height="400" fetchpriority="low" loading="lazy">
</div>
<footer><img src="/map.png" alt="Map to the workshop" width="400" height="300" loading="lazy"></footer>
```
Fallback: none is necessary, because an unknown attribute is ignored. To test: `'fetchPriority' in HTMLImageElement.prototype`.
Support: Baseline Newly available since 2024-10-29, as of 2026-11. Chrome 103, Edge 103 (2022-06), Firefox 132 (2024-10), Safari 17.2 (2023-12).
See also: `performance/optimize-preload-priority`, `performance/optimize-script-priority`

## performance/optimize-preload-priority

Use when: you preload an asset and its default priority is wrong.
Rules:
1. Preload only assets that the browser finds late, such as a video poster or CSS background, because others load in time already.
2. Set `fetchpriority="high"` on the preload of the LCP image, on at most 1 or 2, because image preloads have low default priority.
3. Set `fetchpriority="low"` on secondary fonts and a background video, so they do not compete with the first paint.
4. Keep to 2 image preloads and 2 to 3 font preloads for each page, because too many delay the rest.
5. Set `as` correctly, or the preload is not used. Set `crossorigin` on fonts, also for the same origin, because font requests use CORS.
6. Prefer an `<img>` in the HTML over a preload of a background image, because the scanner finds it.
7. Remove `importance`, because it is obsolete.

Example:

```html
<link rel="preload" as="image" href="/hero.avif" type="image/avif" fetchpriority="high">
<link rel="preload" as="font" href="/mono.woff2" type="font/woff2" crossorigin fetchpriority="low">
```
Fallback: none is necessary, because the preload still works with its default priority. Give correct `as` and `type`. To test: `'fetchPriority' in HTMLLinkElement.prototype`.
Support: Baseline Newly available since 2024-10-29, as of 2026-11. Chrome 103, Edge 103 (2022-06), Firefox 132 (2024-10), Safari 17.2 (2023-12).
See also: `performance/optimize-image-priority`

## performance/optimize-script-priority

Use when: scripts load in the wrong order of importance.
Rules:
1. Set `fetchpriority="high"` on a critical `async` or `defer` script that interaction needs, on at most 1 or 2, because priority is relative.
2. Set `low` on analytics, ads and widgets, together with `async`, `defer` or a module type, so that they neither block nor compete.
3. Set `low` on a blocking script at the end of `<body>`, so that images and CSS go first.
4. Use it only to correct a wrong default, not on each script, because the browser defaults are usually right.
5. Remove `importance`, because it is obsolete.

Example:

```html
<!doctype html>
<html lang="en">
  <head>
    <title>Shop</title>
    <script src="/app.js" async fetchpriority="high"></script>
    <script src="/tracker.js" async fetchpriority="low"></script>
  </head>
  <body>
    <main><h1>Shop</h1></main>
    <script src="/legacy.js" fetchpriority="low"></script>
  </body>
</html>
```
Fallback: none is necessary, because an unknown attribute is ignored. To test: `'fetchPriority' in HTMLScriptElement.prototype`.
Support: Baseline Newly available since 2024-10-29, as of 2026-11. Chrome 103, Edge 103 (2022-06), Firefox 132 (2024-10), Safari 17.2 (2023-12).
See also: `performance/optimize-image-priority`, `performance/deprioritize-background-fetches`

## performance/out-of-order-html-streaming

Use when: slow parts of a page must arrive after the shell in the same response, or HTML must stream into the DOM.
Rules:
1. Send the critical first viewport in order, and put slow or minor parts behind markers, so that they do not hold back the first paint.
2. Use `<?marker>` as an insertion point and `<?start>` to `<?end>` as a range with a loading state. A later `<template for>` with the same name replaces it.
3. Use a marker once. To update again, put a new range in the template content, because the old one is gone.
4. Reserve the size of the placeholder, for example by `aspect-ratio`, to prevent layout shift.
5. Use safe setters, because they sanitize by default. Unsafe setters fit only trusted HTML and run scripts only with `runScripts: true`. With Trusted Types, pass a policy value.
6. Pipe the decoded response into a streaming setter, because it returns a `WritableStream`.
7. Do not split a page into many small patches or depend on script order between templates, because the order is not fixed.
8. Put a polite live region only around the progress text, not the content, and no `role="alert"`, so that users hear little noise.
9. For a slow panel, set `aria-busy="true"`, then `false`, and keep the live region outside it, or it stays silent. Do not move focus.
10. On an app route change, move focus to the start of the new content. Add a progress message only for a noticeable delay.
11. For an infinite list, use a live progress message and `aria-busy` on the list, and leave focus. Menu content and small widgets need neither.
12. Keep focus if the replaced part holds it, because a lost focus point strands keyboard users.

Example:

```js
export async function loadPanel(panel, url) {
  panel.setAttribute('aria-busy', 'true');
  try {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    if ('streamHTML' in Element.prototype) {
      await response.body.pipeThrough(new TextDecoderStream()).pipeTo(panel.streamHTML());
    } else if ('setHTML' in Element.prototype) {
      panel.setHTML(await response.text());
    } else {
      panel.textContent = 'This part is not available in your browser.';
    }
  } finally {
    panel.setAttribute('aria-busy', 'false');
  }
}
```
Fallback: test `'streamHTML' in Element.prototype`. Packages `template-for-polyfill` and `html-setters-polyfill` fill the gaps. Old browsers parse the instructions as comments and the polyfill reads them, so do not rewrite the markers. Check current documentation for the exact markup of a marker name before you write one.
Support: Limited as of 2026-11. `<template for>` and processing instructions: Chrome 150 (2026-06), Edge 150 (2026-07). Static setters: Chrome 157, Edge 157 (2026-11). Streaming setters: no browser. None: Firefox, Safari.
See also: `security/sanitize-untrusted-html`, `security/trusted-types`

## performance/resolution-optimized-pseudo-elements

Use when: a `::before` or `::after` icon must fit format and density without more DOM.
Rules:
1. Use `image-set()` in `content`, or in `background-image` with empty `content`, because a pseudo-element without `content` does not show.
2. Order AVIF, WebP, then PNG or JPEG, with 1x and 2x for each, because order decides between supported formats.
3. Use it only for decoration, because it is not a substitute for real content with a text alternative.

Example:

```css
.tip::before {
  display: inline-block;
  vertical-align: middle;
  content: url("/tip.png");
  content: image-set(
    url("/tip.avif") type("image/avif") 1x,
    url("/tip@2x.avif") type("image/avif") 2x,
    url("/tip.webp") type("image/webp") 1x,
    url("/tip@2x.webp") type("image/webp") 2x,
    url("/tip.png") type("image/png") 1x,
    url("/tip@2x.png") type("image/png") 2x
  );
}
```
Fallback: the plain `content: url()` comes first, and old browsers drop the second declaration. To test: `@supports (content: image-set(url("a.png") 1x))`.
Support: Baseline Widely available, Baseline since 2023-09-18, as of 2026-11. Chrome 113, Edge 113 (2023-05), Firefox 89 (2021-06), Safari 17 (2023-09).
See also: `performance/deliver-optimized-decorative-images`

## performance/schedule-tasks-by-priority

Use when: work of different urgency competes on the main thread.
Rules:
1. Pick the priority by effect on the user: `user-blocking` for work that blocks interaction, `user-visible` (default) for visible work, `background` for analytics, indexing and prefetch.
2. Yield in a callback that runs over 50 ms, because priority controls the start order only.
3. Pass the signal of a `TaskController` to cancel or to change priority later, because a fixed priority cannot change.
4. Do not pass `priority` together with that signal, because the fixed value wins and `setPriority()` has no effect.

Example:

```js
export function runWork(openMenu, drawChart, buildIndex) {
  const controller = new TaskController({ priority: 'background' });
  const failed = (error) => {
    if (error?.name !== 'AbortError') console.error(error);
  };
  scheduler.postTask(openMenu, { priority: 'user-blocking' }).catch(failed);
  scheduler.postTask(drawChart, { priority: 'user-visible' }).catch(failed);
  scheduler.postTask(buildIndex, { signal: controller.signal }).catch(failed);
  return {
    promote: () => controller.setPriority('user-visible'),
    cancel: () => controller.abort(),
  };
}
```
Fallback: test `'scheduler' in window && 'postTask' in window.scheduler`. If you need order or `setPriority()`, import the package `scheduler-polyfill` dynamically only when absent. If you only delay work, use `setTimeout(0)` and check `signal?.aborted` first.
Support: Limited as of 2026-11. Chrome 129, Edge 129 (2024-09), Firefox 142 (2025-08). None: Safari.
See also: `performance/break-up-long-tasks`
