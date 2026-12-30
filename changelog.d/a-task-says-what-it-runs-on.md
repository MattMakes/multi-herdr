- A ticket can name the harness, the model and the effort of its first and of its
  fallback teammate in the new field `Runs on`. Each start of its worker obeys it,
  and the fallback can be the same teammate on another model. horch refuses a
  model, a harness or an effort that cannot start, with the repair, and it says
  what a teammate loses on another harness. `horch ledger status` names a ticket
  that claims an approval of the operator that no workflow shows.
- `horch ledger add` and `horch ledger task` check each field line of a ticket with
  the `horch-ticket` line, as `add-map` and `refresh` do, and refuse a wrong one.
- `horch spawn --resume` keeps the ticket of its session: no second worker starts
  for it, and the resumed session takes no other ticket while it is open.
