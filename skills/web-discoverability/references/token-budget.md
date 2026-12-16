# Page size in tokens

A model reads a page inside a limited context window. A very long page can be
cut off or skipped. Measure the text a crawler keeps, not the raw HTML.

## What to count

Count:

- visible body text
- image `alt` text
- structured data (JSON-LD blocks)
- navigation text (menus, breadcrumbs, footer links)

Leave out:

- style sheets
- scripts
- tracking and analytics code
- tags, attributes and other markup boilerplate

## How to count

- Use a tokenizer if one is available in the session.
- If none is available, estimate: tokens ≈ words × 1.33 (OpenAI's rule of
  thumb of about 0.75 words per token for English text). Mark every number estimated this way with `~`
  and say in the report that the numbers are approximate.

## Default ceilings

These ceilings are adjustable defaults based on judgment. No published
standard sets them. Tell the user they can change them.

| Content type | Default ceiling (tokens) |
| --- | --- |
| Home or landing page | 5,000 |
| Product or service page | 8,000 |
| FAQ page | 10,000 |
| Article or blog post | 15,000 |
| Step guide or how-to | 20,000 |
| Reference or documentation page | 25,000 |

## Table

One row per key page. The status rests on the page's own count, never on an
average across pages.

| URL | Content type | Ceiling | Tokens | Status | Proposed action |
| --- | --- | --- | --- | --- | --- |
| /guides/setup | Step guide | 20,000 | ~31,000 | over | Split into 2 or 3 smaller guides, or add a summary block at the top and trim the examples |

Status values: `ok` (at most 80% of the ceiling), `near` (above 80%, at most
100%), `over` (above the ceiling). The 80% band is this skill's default, not a
sourced figure.

## Fixes for pages over the ceiling

Suggest one or more, and name the page:

1. Split the page into smaller pages, each with one clear topic, linked to
   each other.
2. Add a short summary block right under the top heading, so
   a model gets the answer even if it reads only the start.
3. Trim repeated text, long example lists and boilerplate.

Also list each split page in `llms.txt`, with its own token count.
