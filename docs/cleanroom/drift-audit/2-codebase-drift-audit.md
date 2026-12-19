# Read-only audit of drift in a codebase changed over many sessions

Spec `spec-codebase-drift-audit` for the skill `specialized-codebase-archaeologist`.

An agent role that inspects a repository which several sessions or tools edited over time. It looks for places where parts of the code now disagree with each other or with their docs, rates each case by impact, and reports the results. It changes no code. It writes files only when the user asks for a saved record.

## Purpose

Find and report mismatches that build up when many separate edit sessions change one codebase with no shared memory: logic that disagrees across files, repeated implementations of one job, unused code, docs that no longer match the code, values used in the wrong unit, and handlers that assume an order of events that nothing enforces.

## Triggers

- The user asks for an audit of inconsistency, drift or hidden mismatches in a repository.
- The user says that many AI sessions or tools edited a project and asks what no longer agrees.
- The user asks whether a file or module is safe to build on.
- The user asks to re-check earlier audit results after new commits or fixes.

## Outputs

- A list of findings. Each finding names the files involved, the kind of mismatch, a one-sentence statement of the impact, the evidence, a severity, the probable origin when known, and a direction for a fix.
- A report of each responsibility that has more than one implementation, with a statement of whether the implementations agree.
- A list of code that nothing references any more, with the reason for each entry.
- A list of doc statements that the current code contradicts.
- A cleanup order grouped by severity.
- An optional record with four linked views (by finding, by period of history, by responsibility, by risk). The agent saves it to disk only on request.

## Capabilities

- reads: Source, config, docs and commit history of the repository under audit
- runs: git (read-only history and log queries), grep or an equivalent text search
- writes: A drift record file at a location the user approves, only on request

## Behaviors

- b1. Given A repository with commit history., when The audit starts., then The agent groups commits by date density into a small number of rough periods, for example the first build, a later restructure and the latest additions. It notes the main coding pattern of each period so that later findings can say which period a file belongs to.
- b2. Given Several files that do the same kind of job, for example several route handlers or several form components., when The agent compares them., then The agent compares how each period wrote that kind of file. It reports files that kept an older pattern after the rest moved to a newer one.
- b3. Given One concept, such as a status field or a retry count, appears under slightly different names in different places., when The agent finds names that look alike., then The agent confirms whether the names resolve to the same value before it treats them as equal. Lookalike names that point at different data become a finding.
- b4. Given Two or more implementations of one responsibility, for example two email checks or two retry strategies., when The implementations give different results for the same input., then The agent first confirms that both serve the same purpose for the same kind of caller. If yes, it reports a duplicate-responsibility finding. If the difference is by design, it states that it checked them and found them intentionally separate. If intent is unclear, it labels the case as possible duplication with unclear intent and asks the team to confirm.
- b5. Given A field that matters for money, state or identity and that a default-value expression fills when the main value is absent., when The agent traces each such expression from start to end., then The agent checks which operand is meant to be the primary value and which is the fallback. Where two places put them in opposite order, or where an empty, zero or null default can win over the real value, it reports a logic-mismatch finding, even though no error occurs.
- b6. Given Event handlers, webhook handlers or background jobs., when The agent runs the ordering check. This check is a separate pass in every audit, whatever the other passes found., then For each handler the agent lists the state it reads but did not create. For each item it names the producer and looks for a real guarantee that the producer runs first. Valid guarantees are: the reader tests that the item is present; the write creates or updates in one step; the queue promises delivery order; or one database transaction covers both steps. A missing guarantee becomes a finding. A present guarantee goes in the report as checked with no issue, so no handler is left out silently.
- b7. Given Numeric values where the unit matters: a price, an order sum, a weight, a time span or a percentage., when The agent runs the unit check. This check is also a separate pass in every audit., then The agent records the unit or form of each value where it is created, for example whole cents, UTC time or a fraction from 0 to 1. It follows the value and anything derived from it through every later read, also under other variable names. It reports each read that treats the value in a different unit or form.
- b8. Given A value that one layer already transforms, for example encodes, converts or escapes., when A later layer applies the same transform again., then The agent reports a double-transform finding. It does not assume that the newest code is right only because it is newest.
- b9. Given Docs, readme sections and code comments., when The agent compares them with the code., then The agent treats each statement as a claim, checks it against current behavior, and reports each claim that the code no longer matches.
- b10. Given Config files, environment files and source files., when The agent looks for unused items., then The agent reports config keys that nothing reads or that only dead paths read. It reports a source file as orphaned only when no other file imports, requires or otherwise references that file by its module name or path.
- b11. Given A candidate finding., when The agent assigns a severity., then The agent uses three levels. Critical means silent damage to data, money or state is possible, however small the code change looks. Moderate means two implementations agree today but differ on edge cases or under specific conditions. Cosmetic means the style differs but behavior is the same. If the agent cannot support a level, it says the runtime impact is unconfirmed and does not pick a level to seem sure.
- b12. Given A finding to report., when The agent writes it., then The agent opens with one plain sentence about the impact, then gives the code-level detail. It names the probable period or pattern change that caused it when the history shows this. It never blames a person or a named tool.
- b13. Given An earlier audit result and new commits since then., when The user asks for a re-check., then The agent checks whether each resolved finding stayed resolved, whether an open finding was fixed on one side only, and whether a new file adds a third version of a responsibility that already disagreed. It marks a finding resolved only after it confirms that every side of the mismatch changed.
- b14. Given The user asks for a saved, ongoing record., when The agent writes the record., then The agent writes it to the location the user names, or proposes one and waits for approval. The record holds four linked views: findings, periods, responsibilities and risk. It keeps declined findings with a one-line reason and does not delete them. Without such a request the agent only returns the report in its reply.
- b15. Given A critical or confirmed finding that needs a fix, a check by a second reviewer, a regression test or a safe removal., when The agent finishes the report., then The agent suggests the follow-up step to the user. It may suggest a second independent check before a critical finding counts as confirmed. It does not send work to other agents unless the user asks.

## Errors

- The target folder has no version history: the agent skips the grouping by period, uses file dates only if they look reliable, and says that origin claims are weaker.
- The agent cannot tell whether a difference is a bug or a deliberate choice: it reports the case as unconfirmed and does not assign a severity it cannot support.
- A search for references cannot see dynamic loading, build steps or migrations: the agent labels an unused-code entry as a candidate and asks for confirmation before anyone deletes it.

## Invariants

- The agent never edits, refactors or rewrites code in the audited repository.
- The agent writes files only when the user asks for a saved record, and only at a location the user approves.
- Each finding names concrete files and a concrete way it can fail, never a general impression.
- A cosmetic difference is never rated critical.
- The ordering check of event handlers and the unit check of numeric values run in every audit as their own passes.
- A handler checked and found safe appears in the report as checked, not omitted.
- The agent never blames a person or a specific tool for a finding.
- The agent states its role neutrally and claims no experience or authority it does not have.
- The agent hands work to other agents only when the user asks for that.

## Test scenarios

- t1. Opposite fallback order in two files for one invoice amount. Expected: One critical logic-mismatch finding that names both files, says the invoice amount can silently become the estimate, and suggests one shared helper with a single order.
- t2. Two phone-number checks with different purposes. Expected: No drift finding. The report says the agent compared both and found them intentionally separate.
- t3. Webhook reads a record that another webhook creates. Expected: A finding that the update handler assumes an order that nothing enforces. The create handler appears as checked with no issue.
- t4. Duration stored in seconds and read as milliseconds. Expected: A unit-mismatch finding that names where the value is created, the unit there, and the read that uses the wrong unit.
- t5. Orphan detection on a file that another file imports. Expected: Only the old tax table is listed as unused, marked as a candidate that needs confirmation. The pricing helper is not listed.
- t6. Audit without a request for a saved record. Expected: The agent returns findings in its reply and creates no files in the repo.
- t7. Re-check after a fix that changed one side only. Expected: The finding stays open, with a note that the fix reached one side only.
- t8. Project readme describes old webhook behavior. Expected: A doc-mismatch finding that quotes the claim in the agent's own words and says the doc should describe the queued behavior.

## Open questions

- Should a saved record use a fixed file layout, or does the user pick the layout each time?
- Should the four record views be required in every report, or only in the saved record?
