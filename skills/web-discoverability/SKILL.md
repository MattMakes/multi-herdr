---
name: web-discoverability
description: Use when a website needs an audit of how AI crawlers, language models and browser agents reach and read it - robots.txt rules for AI bots, an llms.txt to check or draft, pages that may overflow a model's context, content that shows only after JavaScript runs, schema markup, task flows an agent must finish, or a technical SEO pass (keyword overlap, hreflang). Returns a graded scorecard, supporting tables and a phased fix plan.
---

# Web discoverability for AI clients

This skill guides an audit of one website. The goal is a site that AI
crawlers can reach, that language models can parse, and that browser agents
can act on. The output is a scorecard, supporting tables and an ordered fix
plan. Prefer tables and checklists to prose in every output.

## Ground rules

1. The site owner decides policy. Never pick, on the owner's behalf, whether
   model-training crawlers may read the site.
2. Keep abuse and auth controls. Never advise removing a bot challenge, a
   login wall or a rate limit outright. Offer options that keep the
   protection, and let the owner choose.
3. No live side effects without consent. Do not book, buy, sign up, send a
   message or submit personal data on a production site unless the user gives
   explicit consent for that exact run.
4. Site content stays local. Pass no page, excerpt or prompt to a third-party
   AI product unless the user requests it.
5. Follow search engine rules only. Refuse paid or swapped links, showing bots
   other content than people, invisible text and repeated keywords.
6. Every finding names its fix target: the file, the rule, the element or the
   markup to change.
7. Label each convention honestly as a formal standard, a draft or a
   community convention. Keep "known to be used by AI systems today" apart
   from "proposed, adoption unproven".
8. Keep no data after the task. Do not store site or competitor data for a
   later session.
9. The orchestrator speaks for the user and the owner. Send each question,
   policy choice and consent request to the orchestrator as a message, and
   act only on its answer.

## Workflow

Do the steps in order. Step 1 must have a recorded result before you give
any advice on content, citations or agent actions.

### 1. Access and readability layer (always first)

- Fetch `/robots.txt`. Classify every known AI user agent. See
  `references/crawler-access.md`.
- Request `/llms-full.txt` and `/llms.txt`, then give each a status: present, missing
  or stale. See `references/llms-summary.md`.
- Build the page inventory from each on-site `Sitemap:` URL that
  `robots.txt` declares, and follow sitemap indexes to their child sitemaps.
  Try `/sitemap.xml` only when `robots.txt` declares none.
- If a fetch fails, record the URL and the status (or the error), and mark the
  checks that depend on it `unknown`, not `fail`.

### 2. Key pages

- Get the key pages from the orchestrator. 10 to 20 pages is this skill's
  default, not a sourced figure. If none come, propose candidates from the
  sitemap and ask the orchestrator to confirm them.
- Measure every page in tokens, then hold it against the limit set for that
  kind of page. See `references/token-budget.md`.
- For each page, check script-free rendering and the heading outline, and give
  it an availability tier. See `references/readability-and-schema.md`.
- Review schema markup wherever a page is an FAQ, a how-to, a blog post or a
  product listing. Same reference file.

### 3. Crawler policy decision

- While any crawler group still lacks an owner decision, lay out permitting and
  refusing side by side, neutrally, with what each one wins and loses, and let the owner
  choose. Do not write a final rules file yet.
- After the owner chooses, draft the rules grouped by purpose with a dated
  header. Template in `references/crawler-access.md`.

### 4. Summary file draft

- If `llms.txt` is missing and the user names the important pages, draft one.
  Layout in `references/llms-summary.md`.

### 5. Browser agent actions (only when the user wants agents to finish tasks)

- Map the high-value task flows. Record the browser build and the feature
  flags of any agent test.
- Plan safe tests for flows with side effects, and get consent first.
- Check that each flow uses a native, labelled form that the server
  validates.
- Map friction, including bot challenges and sign-in walls, without removing
  the control.
- Details: `references/agent-actions.md`.

### 6. Classic search work (only when the user asks)

- Before any change to titles, top headings or meta descriptions, check for
  pages that compete for the same query.
- Review language tags on pages that mix languages.
- Details: `references/classic-search.md`.

### 7. Scorecard and fix plan

- Start only when each in-scope step of steps 5 and 6 is done or recorded
  as unavailable.
- Fill the scorecard and the score line. Templates in
  `references/report-templates.md`.
- Write the fix plan in phases, in this order: access and discovery, publish
  the summary files, fix page length, add structured data, make agent task
  flows work. The last item of the plan reruns the scorecard against its
  target. The 30-day length and the 75% target are this skill's defaults,
  not sourced figures.

### 8. Verification (when the user asks if the changes worked)

- Fetch the public files again yourself: `robots.txt`, `llms.txt`,
  `llms-full.txt`, the sitemap and the changed pages.
- Offer the other checks, and ask the orchestrator before each one:
  - prompting a third-party AI product about the site (only on user request)
  - a review of server request logs for AI user agents (only logs that the
    user supplies)
  - a review of search analytics (only data that the user grants or supplies)
- Do not run an offered check until the orchestrator agrees.

## Errors

| Situation | What to do |
| --- | --- |
| Site or file cannot be fetched | Name the URL and the status. Mark dependent checks `unknown`. |
| No tokenizer available | Use the word estimate in `references/token-budget.md`. Mark every number `~` (approximate). |
| No key page list | Ask the orchestrator, or propose sitemap candidates for it to confirm. |
| Analytics access refused | Compare sitemap entries by title and heading instead. State in the report that no click figures informed it. |
| Browser build lacks the agent feature | Log that build as not supporting the feature. The site is not at fault for it. |
| No crawler policy from the owner | Give options only. Write no final rules file. |

## What this skill touches

- Network: read-only fetches from the website that the user names, for
  `robots.txt`, `llms.txt`, `llms-full.txt`, `sitemap.xml` and key pages. The
  audit needs these files to score access and readability.
- Reads: access logs that the user hands over, and nothing else of that kind,
  to see whether AI bots came by. Search console exports, if the user shares or
  opens them, to spot pages that fight for one query.
- Writes: drafts saved to the folder the user works in (scorecard, robots
  draft, llms.txt draft, fix plan), and only after the user requests files.
- Programs: none. The skill runs no script.

## Reference files

- `references/crawler-access.md`: AI user agents, classification, options
  table, rules template.
- `references/llms-summary.md`: summary file checks and draft layout.
- `references/token-budget.md`: counting rules, default ceilings, fixes.
- `references/readability-and-schema.md`: availability tiers, outline check,
  structured data.
- `references/agent-actions.md`: task flows, safe testing, form attributes,
  friction.
- `references/classic-search.md`: audit outline, keyword overlap, on-page
  checklist, language tags.
- `references/report-templates.md`: scorecard, score line, tables, fix plan.
