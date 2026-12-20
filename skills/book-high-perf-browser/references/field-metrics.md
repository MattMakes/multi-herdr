# Field metrics: debugging and measurement

Thresholds (web.dev, Core Web Vitals): LCP at most 2.5 s, INP at most 200 ms, CLS at most 0.1, at the 75th percentile of page views. TTFB at most 800 ms and FCP at most 1.8 s support them.

## LCP is poor

Split LCP into its 4 measured subparts, in time order, and fix the largest one:

1. TTFB: slow server or no edge cache. See `transport.md` and `caching.md`.
2. Resource load delay: the LCP resource starts late, for example a background image or a client-rendered hero that only CSS or JS reveals. Put it in the HTML, or `preload` it.
3. Resource load duration: the image is too heavy or too large for the screen. Use AVIF or WebP, `srcset`, and `fetchpriority="high"`.
4. Element render delay: the resource has arrived but the element is not yet painted, because of render-blocking CSS or scripts, long main-thread tasks, hydration, or code that keeps the element hidden. See `render-and-assets.md`.

A text LCP element has no resource, so its time after TTFB is all element render delay.

## INP is poor

Find main-thread tasks longer than 50 ms (the long-task limit of the W3C Long Tasks API) near the slow interactions (Performance panel, Long Animation Frames API). Then:

- break the work into chunks and yield between them, with `scheduler.yield()` where supported and a `setTimeout` fallback
- in the event handler, update the visible state first, and defer the rest
- read layout (`offsetHeight`, `getBoundingClientRect`) for all elements first, then write styles, so that the browser does not lay out again on each read
- split code so that less JS parses and runs during the interaction

```js
async function processInChunks(items, handle) {
  for (let i = 0; i < items.length; i++) {
    handle(items[i]);
    if (i % 50 === 49) {
      if (globalThis.scheduler && scheduler.yield) await scheduler.yield();
      else await new Promise((r) => setTimeout(r, 0));
    }
  }
}
```

## CLS is poor

Look for:

- images, video and iframes with no `width` and `height`
- banners, ads, consent bars or embeds inserted above content after load
- a web font swap that changes line length

Fix by reserving space: size attributes, `min-height` or `aspect-ratio` on slots, overlays in place of inserted bars, and metric-matched fallback fonts.

## Measuring

- Real-user (field) data decides whether users have a problem. Collect it with RUM (for example the `web-vitals` library) or read the public Chrome UX Report.
- Lab runs (Lighthouse, WebPageTest) reproduce a problem and show its cause. A lab run has no real input, so it reports Total Blocking Time (TBT) in place of INP.
- Add a performance budget to CI. Fail the build when a lab LCP, TBT, CLS or bundle size goes over its limit.
- The public field data is a rolling 28-day window. After a fix ships, the public numbers take about 28 days to show it fully. Your own RUM shows it sooner.
