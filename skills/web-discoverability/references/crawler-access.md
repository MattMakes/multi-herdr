# Crawler access (robots.txt)

## Known AI user agents

The list changes over time. This one is as of 2026-06. Treat it as a starting
set and add agents the owner cares about.

| Token | Operator | Main purpose | Group |
| --- | --- | --- | --- |
| `GPTBot` | Chat assistant vendor | Model training and browsing | Training |
| `ClaudeBot` | Chat assistant vendor | Crawling for its assistant | Training |
| `PerplexityBot` | Answer engine | Live retrieval with cited answers | Retrieval |
| `Google-Extended` | Search company | Controls model-training use only. Normal search indexing is not affected | Training |
| `Applebot-Extended` | Device maker | Controls model-training use only | Training |
| `CCBot` | Open web dataset project | Bulk dataset collection, used by many downstream groups | Dataset |
| `Bytespider` | Training data collector | Training data collection | Dataset |

Groups:

- Retrieval: fetches pages live to answer a user, often with a citation and a
  link back.
- Training: collects pages to train models.
- Dataset: collects pages in bulk for datasets that other parties reuse.

Some vendors run more than one agent with different purposes. When the owner
wants fine control, look up the vendor's current agent list and add the
extra tokens.

## Classify each agent

Read the file group by group. For each agent in the table, record exactly
one status:

| Status | Meaning |
| --- | --- |
| allowed | A group names the agent and allows the path, or only the wildcard group exists and it allows the path |
| blocked-explicit | A group that names the agent disallows `/` |
| blocked-wildcard | No group names the agent, and the `*` group disallows `/` |
| not-mentioned | No group names the agent, and no wildcard block applies |
| partial | Some paths are disallowed, others allowed. List the blocked paths |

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
| Retrieval | The site can appear in AI answers with citations and send referral visits | Fewer or no AI citations. Content is not fetched live |
| Training | Content may shape future models. Possible brand recall in model answers | Content is kept out of training by vendors that honor the token. No direct traffic is lost |
| Dataset | Content enters public datasets that many parties reuse | Content stays out of new snapshots. Past snapshots are not affected |

Both choices are valid. Present them with equal weight. Rules files are a
request, not an enforcement: a crawler that ignores them is not stopped.

## Rules template (after the owner chooses)

Sort the bots into blocks by what they do. Open the file with a comment that
carries today's date. Each block gets exactly the owner's decision for it, with no extras.

Example for "allow retrieval, refuse training, block dataset collectors":

```
# AI crawler policy, set by the site owner on YYYY-MM-DD
# Retrieval: allowed. Training: blocked. Dataset collection: blocked.

# Live retrieval agents
User-agent: PerplexityBot
Allow: /

# Model training agents
User-agent: GPTBot
User-agent: ClaudeBot
User-agent: Google-Extended
User-agent: Applebot-Extended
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
