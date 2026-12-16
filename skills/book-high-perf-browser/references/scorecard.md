# Scorecard

## The 8 checks

Each check is pass or fail. A check with no data is unknown. An unknown check turns the score into the range of scores it allows (see "Missing data").

| # | Check | Passes when |
|---|---|---|
| C1 | TTFB | at most 800 ms |
| C2 | LCP | at most 2.5 s |
| C3 | INP | at most 200 ms |
| C4 | CLS | at most 0.1 |
| C5 | Hashed static assets | file names of JS, CSS, fonts and images carry a content hash, and they are served with a 1-year `max-age` |
| C6 | Modern protocol | HTTP/2 or HTTP/3 is on for the page and its main asset hosts |
| C7 | No costly render blockers | the lab trace or audit shows that no CSS or sync JS in the head measurably delays first paint |
| C8 | Text compression | representative HTML, CSS, JS, JSON and SVG responses go out with Brotli or gzip when the request accepts one of them |

C1 to C4 are the metric checks. C5 to C8 are the delivery checks.

## Metric bands

A failed metric check is either "needs work" or "poor". The bands are the ones web.dev publishes for each metric:

| Metric | Good | Needs work | Poor |
|---|---|---|---|
| TTFB | ≤ 800 ms | over 800 ms, up to 1800 ms | > 1800 ms |
| LCP | ≤ 2.5 s | over 2.5 s, up to 4.0 s | > 4.0 s |
| INP | ≤ 200 ms | over 200 ms, up to 500 ms | > 500 ms |
| CLS | ≤ 0.1 | over 0.1, up to 0.25 | > 0.25 |

## Score rules

Apply the first rule that matches.

1. 1 or more metrics poor: the score is 3 or less. Start at 3 and take off 1 for each poor metric after the first, down to 0.
2. All 4 metrics good and all 4 delivery checks pass: 10 when FCP is known and at most 1.8 s, else 9.
3. All 4 metrics good and 1 or more delivery checks fail: 6 when exactly 1 delivery check fails, 5 when 2 or more fail.
4. No metric poor, 1 or more metrics need work, all 4 delivery checks pass: 8 when 1 metric needs work, 7 when 2 or more do.
5. No metric poor, 1 or more metrics need work, 1 or more delivery checks fail: 4.

Rules 4 and 5 fill the scores 7, 8 and 4, which the other bands do not use. A site with no poor metric and clean delivery is close to good, so it scores above a site with a delivery gap. A site with a slow metric and a delivery gap has 2 kinds of problems, so it scores just above the poor band.

## Missing data

With neither metrics nor an audit report, do not score. Say that a score needs these 8 facts, and ask for them:

1. TTFB (p75 of field data, or a lab value)
2. LCP
3. INP from field data. A lab Total Blocking Time is not INP: report it on its own line and keep C3 unknown
4. CLS
5. Do static file names carry a content hash, and what `Cache-Control` do they get?
6. Which HTTP version serves the page and its assets?
7. Which CSS and JS in the head block render, and how long does the lab trace show they delay first paint?
8. Which `Content-Encoding` do representative text responses use when the request sends `Accept-Encoding: br, gzip`?

When only some facts are present, try each value an unknown check can take and report the lowest and highest score the rules give, plus the list of unknown checks. Give 1 score only when every unknown leaves it the same. Example: 1 poor metric and 3 unknown metrics give 0 to 3, because each unknown metric could also be poor.

## Fix for each failed check

| Check | Typical fix |
|---|---|
| C1 TTFB | serve HTML from a CDN edge, cache rendered pages, cut origin work, reuse connections to the database and backends, use TLS 1.3 |
| C2 LCP | make the LCP element discoverable in the HTML, `fetchpriority="high"` or `preload` on it, remove render blockers, shrink and resize the image |
| C3 INP | split long tasks, yield with `scheduler.yield()`, paint feedback first, batch layout reads before writes, split code |
| C4 CLS | `width` and `height` on images and video, reserved space for ads, embeds and banners, `font-display` with matched fallback metrics |
| C5 | content-hash the build output, then `Cache-Control: public, max-age=31536000, immutable` |
| C6 | enable HTTP/2 at the server or CDN. Add HTTP/3 at the edge when the CDN offers it |
| C7 | `defer` the blocking scripts, give conditional stylesheets a `media` attribute, remove unused CSS, and inline critical CSS where the trace shows the stylesheet delays first paint |
| C8 | Brotli first, with gzip as the fallback for clients that do not send `br` in `Accept-Encoding` |

Details for each fix are in the topic files.

## Worked score: green metrics, no compression

Input: TTFB 420 ms, LCP 1.9 s, INP 140 ms, CLS 0.04. Hashed assets yes, HTTP/2 yes, no costly blockers yes, compression no for a request that accepts `br, gzip`.

All 4 metrics are good and 1 delivery check fails, so rule 3 gives 6.

```
Score: 6/10
Failed checks:
- C8 Text compression: text responses go out uncompressed.
Fixes:
- C8: turn on Brotli at the server or CDN edge for HTML, CSS, JS, JSON and SVG,
  and keep gzip for clients that do not accept br. Then check the
  Content-Encoding header of each text response.
```

If the edge cannot do Brotli, gzip alone still gives most of the saving.

## Worked score: news site, ads that load late

Input: CLS 0.31, ads injected after load. Every other check passes.

CLS 0.31 is above 0.25, so it is poor. Rule 1 gives 3.

```
Score: 3/10
Failed checks:
- C4 CLS: 0.31, poor. Ad slots push the article down when they fill.
Fixes:
- C4: give each ad container a min-height equal to its most common creative
  size, so the space exists before the ad arrives, and give each image and iframe
  its width and height attributes.
```

```css
.ad-slot--leaderboard { min-height: 90px; }
.ad-slot--mpu { min-height: 250px; }
```
