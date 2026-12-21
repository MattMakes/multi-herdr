# Inter-agent messages and artifacts are durable task-ledger records

Every message between the operator, the orchestrator and the workers of a
run is a row in the `events` table of the task ledger. A line from `horch
tell` becomes a `question`, `blocked`, `answered` or `note` event with the
`mail_id`, the sender role, the receiver role and the whole text. A handoff,
a spooled long message, a spawn brief, a ticket and a report is a file in the
evidence folder (`<ledger dir>/evidence/`, `~/.horch/evidence/` by default)
with a row in `run_files` that holds its SHA-256. Durable mail stays the
queue that delivers and acknowledges a line. The task ledger is the record of
it. Nothing about a trail is derived from a transcript or from a pane
screen.

The telemetry store keeps no message, prompt or file content (TEL-11). A
search of skills or teammates is the same: a `searches` row holds the number
of query terms and the SHA-256 hash of the query, and no store holds the query
text.

A transcript is private to its harness, a pane screen scrolls away, and the
sweeper of the state root deletes a handoff folder when a session ends. A
trail that depended on them would lose the answer to "who told whom what".
Keeping the text in the task ledger keeps it next to the task that it
explains, and keeping it out of telemetry keeps that store free of content.

## Consequences

- A reader of a trail (`horch ledger events`, `horch ledger facts`, the run
  board) reads the task ledger and the evidence folder only.
- `horch ledger facts --records [--json]` prints these records: run states,
  wait spans, messages, questions, conflicts, changed files, compactions,
  searches, run files, automatic spawns and merge checks. A family with no
  rows prints `not recorded` (`"recorded": false` in JSON). `horch ledger
  facts --json` without `--records` keeps the bytes of `GET
  /api/runs/<slug>/board` ([ADR 0233](0233-missing-run-board-signals-pass-through-one-fact-adapter-shared-by-cli-and-http.md)).
- The sweeper of the state root never deletes the evidence folder.
- An old run has no `run_files` rows. A reader says `not recorded` for it and
  does not guess.
- A new kind of message or file is a new enum word in the model and a row in
  the task ledger, never a copy into the telemetry store.
- The fixed 5-pane `orchestration` recipe runs without a task ledger. Its
  messages are outside this trail.
