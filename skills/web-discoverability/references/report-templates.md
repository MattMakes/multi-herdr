# Report templates

## Scorecard

Score each check: pass = 2 points, partial = 1, fail = 0. A check with
status `unknown` (fetch failed) scores nothing and is left out of the
points possible. List it under the table with the URL and status.

Required checks: `robots.txt` reachable, AI agents classified, and every
in-scope Parsability check. While a required check is `unknown`, or the
points possible are 0, write `verdict withheld` in place of the target
verdict.

Optional checks, such as `llms-full.txt`, score only when the owner selects
them. Otherwise list them under the table with their status and no points.

### Discovery

| Check | Status | Detail |
| --- | --- | --- |
| `robots.txt` reachable | pass / partial / fail / unknown | |
| AI agents classified, no accidental block | | |
| `sitemap.xml` present and listed in `robots.txt` | | |
| `llms.txt` present and current | | |
| `llms-full.txt` present and current (optional) | | |

### Parsability

| Check | Status | Detail |
| --- | --- | --- |
| Key pages within token ceilings | | |
| Main content visible without scripts | | |
| Heading outline valid | | |
| Key pages in tier 1 or 2 | | |
| Structured data on eligible pages | | |

### Agent task flows

| Check | Status | Detail |
| --- | --- | --- |
| Key flows mapped | | |
| Forms native, labelled and named | | |
| Side-effect flows confirmed by a human before the final submit | | |
| Agent friction has options that keep protection | | |

Leave out the agent task flows section when the user did not ask for
browser agent work, and say so.

## Score line

```
Score: <earned> / <possible> points (<percent>%). Coverage: <scored checks> of <in-scope checks> checks. 30-day target: <ceil(possible × 0.75)> points (75%), or verdict withheld.
```

The point values, the 30-day length and the 75% target are this skill's
defaults, not sourced figures.

## Fix plan

Each item names the fix target (file, rule, element or markup) and the
scorecard check that it fixes.

| Phase | Days | Focus | Items |
| --- | --- | --- | --- |
| 1 | 1 to 5 | Access and discovery: `robots.txt`, sitemap, script-free content | |
| 2 | 6 to 10 | Put the summary files (`llms.txt`, then `llms-full.txt`) live | |
| 3 | 11 to 18 | Pages over the token ceiling | |
| 4 | 19 to 25 | Structured data | |
| 5 | 26 to 30 | Agent task flows (if in scope), then rerun the scorecard against the target | |

## Convention labels

Use these labels when the report names a convention:

| Item | Label |
| --- | --- |
| `robots.txt` | Formal standard (RFC 9309) |
| AI user agent tokens | Vendor convention |
| `sitemap.xml` | Widely adopted protocol |
| `llms.txt`, `llms-full.txt` | Community convention (proposed September 2024), adoption unproven as of 2026-06 |
| schema.org types | Published vocabulary |
| `hreflang` | Search engine convention, widely supported |
| Agent capability or permission manifests | Emerging proposals, unproven as of 2026-06 |
