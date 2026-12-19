# Worked cases

Each case gives the setup and the outcome the audit must produce.

## 1. Invoice amount with reversed fallbacks

Setup: the billing module prefers the stored invoice amount and uses an
estimate only as backup. The API layer uses the estimate and falls back to the stored
amount only when the estimate is empty.

Outcome: one critical logic-mismatch finding. It names both files. Its
impact line says the invoice can quietly show the estimate in place of the
stored amount. The fix direction is one shared helper with one fixed
order, which both places call.

## 2. Two phone checks for different jobs

Setup: a validator that admits only 10-digit domestic numbers feeds text
messages inside the country. Another validator admits foreign numbers on the profile
form.

Outcome: no drift finding. The responsibilities section lists both checks
with the verdict "compared, intentionally separate".

## 3. Update webhook depends on create webhook

Setup: the handler for shipment changes fetches the shipment record and
never tests whether it is there. Only the handler for new shipments writes
that record. The queue makes no promise about order.

Outcome: a finding that the change handler relies on an order nobody
enforces, with what happens when the update arrives first. The ordering
pass lists the create handler as "checked, no issue".

## 4. Timeout in seconds used as milliseconds

Setup: a session timeout is stored as 1800, meaning seconds. A scheduler
hands the number directly to a timer that takes milliseconds.

Outcome: a unit-mismatch finding. It names the creation site, says the
unit there is seconds, and names the scheduler read that treats it as
milliseconds (a 1.8 second timer in place of 30 minutes).

## 5. Orphans among three modules

Setup: a controller, a pricing helper that the controller imports, and a
legacy tax table with no importer at all.

Outcome: the unused list holds only the old tax table, labeled "candidate,
confirm before deletion". The pricing helper is absent from that list.

## 6. One-time check, no record asked for

Setup: the requester asks for a single drift check.

Outcome: the findings come back in the reply. The audit creates no file in
the repository or anywhere else.

## 7. Re-check after a one-sided fix

Setup: an earlier finding said two date formatters disagree. A newer
commit edits just one formatter, and the two still give different output
for dates in another time zone.

Outcome: the finding stays open, with the note "fix reached one side only",
the formatter that still differs and the time-zone case. Had the edit made
both formatters agree in every named case, the finding would close.

## 8. Readme with outdated webhook story

Setup: the readme says each event arrives alone and is processed inline.
The code now puts events on a queue and upserts events that arrive out of
order.

Outcome: a doc-mismatch finding. It restates the readme claim in new words
and says the readme should explain the queue and the out-of-order upsert.
