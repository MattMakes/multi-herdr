# Hook logs and journal summaries are bounded local stores separate from the TEL-11 token and quota files

The work journal needs a short view of what an operator or a worker asked for. TEL-11
keeps every token and quota file free of prompt text, emails, account ids and
credentials. horch keeps that rule for those files, and puts the journal text in 2
separate stores: `<state root>/telemetry/hooks-YYYY-MM.jsonl` (`telemetry/hooks.rs`)
for hook events, and `<state root>/telemetry/journal-summaries-YYYY-MM.jsonl` for the
1-line summary of an ended operator session. Only these 2 files hold a 1-line prompt
preview or a 1-line summary. `events-*.jsonl`, `invocations-*.jsonl`, `quota.json`,
`quota-history-*.jsonl` and `snapshot.json` never receive one.

Each store is bounded. A hook event keeps only the allowlisted fields of
`docs/specs/work-journal.md` Decision 2. A per-harness deserializer reads only those
fields and drops every other field of the payload, so an email, an account id, a
token, tool input and tool output never reach disk. A prompt preview is 1 line of at
most 200 characters, and a tool name at most 80. A line is under 4096 bytes, written
with 1 `write_all` in append mode, to a file of mode `0600`. Month files are deleted
400 days after their last day.

## Consequences

- TEL-11 tests stay valid for the token and quota files. A new journal file must be
  added to this ADR, and not to those files.
- A hook line of 4096 bytes or more is refused, not cut. `horch hook` then fails open.
- An event with a call or turn id has an id that repeats on a duplicate delivery, and
  the reader drops the repeat. An event without one gets a counter only when its id
  is already in the last 64 KiB of the month file.
- No lock guards the hook log. 2 processes can rarely race on the counter check, and
  then the reader keeps 1 of the 2 events.
