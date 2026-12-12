# Teammate eligibility reads roster facts only and never quota

`horch teammates search` gives each offered teammate 1 class, `eligible` or
`related`. The class reads only the roster, the skill graph and the facts of
the project: `offered`, `offer_when`, the links of the teammate and the text
of the query. It never reads quota, pool headroom or harness health. `horch
route <teammate>` stays the 1 place for that decision.

- **Left out, reason `not_offered`:** `offered: false`, or `offer_when`
  matches nothing in the project. 1 line counts the teammates left out.
- **`eligible`:** a strong link (`expects`, `in_phase`, or a `conditional`
  link whose `when` matches) to a skill that matches the query, or a name or
  `brief_description` that matches `ELIGIBLE_IDENTITY_WORDS` (2) or more query
  words.
- **`related`:** scored above 0, but only through weak links, an unmatched
  `conditional` link or persona text.

Generic teammates can take any ticket, so they have no class. They are listed
in `fallbacks`, the `FALLBACKS` (3) best by score and then by name.

A ranking that mixed quota into the score would change from hour to hour, and
the orchestrator could not tell a weak match from a tight pool. Keeping the 2
decisions apart lets each be read and tested alone.

## Parameters

- **`ELIGIBLE_IDENTITY_WORDS` = 2.** A short `brief_description` matches 1
  query word by chance too often. 2 words show that the teammate describes
  the work.
- **`FALLBACKS` = 3.** The orchestrator reads "match, else fall back", and
  3 generic teammates give a choice across pools.

## Consequences

- **The orchestrator runs 2 commands.** `horch teammates search` names the
  persona, and `horch route` confirms quota before the spawn.
- **`horch skills search` ranks every teammate as before.** It leaves none
  out and gives no class.
- **The briefing names both commands on adjacent lines,** and the Codex
  orchestrator execpolicy allows the exact prefix `horch teammates search`
  and nothing else under `horch teammates`.
