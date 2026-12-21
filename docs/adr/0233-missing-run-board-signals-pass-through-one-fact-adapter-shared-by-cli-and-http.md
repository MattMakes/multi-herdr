# A missing run-board signal passes through 1 fact function that the CLI and HTTP share

The task ledger does not record every signal that the run board wants, for
example the reason of a wait, an operator question or the time of a PR merge.
Each such signal is a `Fact<T>`, which serializes as
`{"recorded": true, "value": ...}` or `{"recorded": false, "reason": "..."}`.
Each fact family has 1 function in
`crates/horch-core/src/telemetry/query/run_board/facts.rs`. `horch ledger facts
--json` and `GET /api/runs/<slug>/board` call the same query and use the same
encoder, so the same records and clock give the same bytes. The page shows a
value or `not recorded yet`; it does not read tables or schema versions, and it
computes no rule of its own.

A guess or a zero for a missing signal would read as a measured fact, such as
"0 questions waiting". Rules in JavaScript would give the page and the
orchestrator different numbers.

## Consequences

- When the task ledger starts to record a signal, only its fact function
  changes. No route, command or page code changes.
- A total that lacks a part says `at least` or `no estimate`.
- A new missing signal gets a new fact function, not a branch in a route or
  in the page.
- A change of the JSON shape that breaks a reader raises `schema_version`.
