# Crawler access (robots.txt)

## Known AI user agents

The list changes over time. This one is as of 2026-06. Treat it as a starting
set and add agents the owner cares about.

| Token | Operator | Main purpose | Group |
| --- | --- | --- | --- |
| `GPTBot` | Chat assistant vendor A | Collects pages for model training | Training |
| `OAI-SearchBot` | Chat assistant vendor A | Builds the index for its search answers | Search |
| `ChatGPT-User` | Chat assistant vendor A | Fetches a page when a user asks | User request |
| `ClaudeBot` | Chat assistant vendor B | Collects pages for model training | Training |
| `Claude-SearchBot` | Chat assistant vendor B | Builds the index for its search answers | Search |
| `Claude-User` | Chat assistant vendor B | Fetches a page when a user asks | User request |
| `PerplexityBot` | Answer engine | Builds the index for its cited answers | Search |
| `Perplexity-User` | Answer engine | Fetches a page when a user asks | User request |
| `Google-Extended` | Search company | Controls use for model training and for grounding answers in some of its AI products. Does not control Google Search, which `Googlebot` governs | Training and grounding |
| `Applebot-Extended` | Device maker | Controls model-training use only | Training |
| `CCBot` | Open web dataset project | Bulk dataset collection, used by many downstream groups | Dataset |
| `Bytespider` | Training data collector | Training data collection | Dataset |

Groups:

- Search: indexes pages so an AI search product can cite them and link back.
- User request: fetches 1 page live because a user asked for it.
- Training: collects pages to train models.
- Training and grounding: 1 token covers both training and answer grounding.
  Blocking it removes the site from both uses. Present it as its own group.
- Dataset: collects pages in bulk for datasets that other parties reuse.

Vendors add and rename agents. Before the report, check each vendor's
current agent list and add tokens the table lacks.

## Classify each agent

First apply the RFC 9309 matching rules:

1. Merge every group that names the agent into 1 rule set. If no group names
   it, use the merged `*` groups.
2. For each path, the rule with the longest matching path wins. On a tie,
   `Allow` wins.

Then record exactly 1 status per agent:

| Status | Meaning |
| --- | --- |
| allowed | No path of the site is disallowed for the agent |
| blocked-explicit | A group that names the agent disallows `/`, and no `Allow` reopens a path |
| blocked-wildcard | No group names the agent, the `*` rules disallow `/`, and no `Allow` reopens a path |
| not-mentioned | No group names the agent, and the `*` rules block no path |
| partial | Some paths are disallowed and others allowed. List the blocked and reopened paths |

A group that names the agent replaces the `*` group for that agent. The
agent does not also follow the `*` rules.

Mark a block `possibly accidental` when no comment in the file and no note
from the owner explains it. A wildcard `Disallow: /` that names no AI agent
is the usual case: it often comes from a staging setup or an old template.

## Options table (owner decides)

When the owner has no stated policy, show this table and ask for a choice
per group. Do not draft a final file before the owner answers.

| Group | If allowed | If blocked |
| --- | --- | --- |
| Search | The site can appear in AI search answers with citations and send referral visits | Fewer or no AI search citations |
| User request | An assistant can open a page that a user asks about | Assistants cannot read the page for a user who asks |
| Training | Content may shape future models. Possible brand recall in model answers | Vendors that honor the token leave future crawls out of training. Data already collected, or obtained another way, falls under each vendor's own policy. No direct traffic is lost |
| Training and grounding | Content may train models and ground answers in that vendor's AI products | Both uses stop for that vendor's honored token. Its classic search is not affected |
| Dataset | Content enters public datasets that many parties reuse | Content stays out of new snapshots. Past snapshots are not affected |

Both choices are valid. Present them with equal weight. Rules files are a
request, not an enforcement: a crawler that ignores them is not stopped.

## Rules template (after the owner chooses)

Sort the bots into blocks by what they do. Open the file with a comment that
carries today's date. Each block gets exactly the owner's decision for it, with no extras.

Example for "allow search and user requests, refuse training and grounding,
block dataset collectors":

```
# AI crawler policy, set by the site owner on YYYY-MM-DD
# Search: allowed. User request: allowed. Training: blocked.
# Training and grounding: blocked. Dataset collection: blocked.

# AI search and user-request agents
User-agent: OAI-SearchBot
User-agent: ChatGPT-User
User-agent: Claude-SearchBot
User-agent: Claude-User
User-agent: PerplexityBot
User-agent: Perplexity-User
Allow: /

# Model training agents
User-agent: GPTBot
User-agent: ClaudeBot
User-agent: Applebot-Extended
Disallow: /

# Training and grounding
User-agent: Google-Extended
Disallow: /

# Bulk dataset collectors
User-agent: CCBot
User-agent: Bytespider
Disallow: /

# Everyone else
User-agent: *
Allow: /

Sitemap: https://example.com/sitemap.xml
```

Keep any rule for non-AI crawlers that already exists, unless the owner asks
to change it. If the wildcard group blocked the site by accident, the owner
must confirm before the draft opens it.

## Report rows

- One row per agent: token, group, status, `possibly accidental` yes or no,
  fix target (the line or group to change).
- `robots.txt` is a formal standard (RFC 9309). The AI tokens are each
  vendor's own convention.
