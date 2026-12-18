# Teammate search ranks a ticket on its title and Goal, and damps by category

`horch teammates search --file <ticket>` ranked the whole ticket. The field
block (`**Persona:**`, `**Skills:**`, `**Own:**`, `**Check:**`) and the format
words outweighed the work, and the named persona matched itself. A project
file glob added `PROJECT_BOOST` once for each linked skill, so every teammate
of a stack led every ticket of that stack.

- **Query:** a ticket file adds only its `# Title` and its `## Goal` section to
  the query. A text with neither stays whole.
- **Kind:** the `**Kind:**` of the ticket filters teammates by `phase`.
  `feature`, `refactor` and `docs` keep `implementation`; `quality` and
  `security` keep `implementation` and `validation`; `report` keeps `research`
  and `plan`. A teammate with no phase always stays.
- **Project boost:** a teammate takes the largest project part of its used
  links, not their sum.
- **Project offer:** when the request has a project, a teammate whose
  `offer_when` globs match no project file is left out, also without
  eligibility (`horch skills search`).
- **Category damping:** `UNNAMED_DOMAIN_FACTOR` (0.5) applies to a skill whose
  `category` the query does not name. `general` is never damped. A skill with
  no `category` falls back to its id prefix (`DOMAIN_MIN_SKILLS`, ADR 0211)
  until every skill carries a category. Without the fallback the
  `skill_search_rank` and `start_together_rank` floors fall.
- **Generic tiers:** `opus-domain`, `opus-hardening` and `sonnet-feature` are
  `generic: true`. Their `brief_description` names a model and an effort, not
  a domain.

## Consequences

- The `start_together_rank` floors are lower, because the 3 tier teammates are
  fallbacks now and never in the set to start together.
- When the last skill gets a `category`, delete the id-prefix fallback and
  `DOMAIN_MIN_SKILLS`.
