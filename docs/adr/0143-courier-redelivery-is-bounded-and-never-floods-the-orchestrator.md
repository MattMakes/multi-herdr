# Courier redelivery is bounded and never floods the orchestrator

The courier in `crates/horch/src/cmd/mail.rs` (`OrchestratorPush`) sends a
message's full text to the orchestrator 1 more time only when the message
had no first push or its first push can have missed (no reachable pane, or
`/login`). All other unread mail is summarised in an occasional single
digest line. A digest is not mail and is never redelivered. This follows
the incident of 2026-11-05: a reachable orchestrator holding 25 unread
lines was flooded by full-text resends. Such an orchestrator now gets
digests only: no full text again and no NOTE.

A worker gets the full text of its unread mail again, at most 6 times
(`REDELIVERY_LIMIT`). The gaps of the redeliveries stop growing after the 6th
(17.5 min), and a worker that ignored 6 lines at its prompt does not read the
7th. When the next one is due, the orchestrator gets 1 NOTE for that mail. The
mail stays unread, and the worker gets it with `horch inbox`. No limit deletes
or acknowledges mail.

## Consequences

- A held pane can miss hours of scheduled retries. `mail::redeliver_due`
  skips the missed slots (`first_attempt_after`) instead of replaying them
  on consecutive courier polls.
- `redeliver_due` anchors the next retry to the time of the actual
  attempt, failed pushes included, so a slow herdr call or a suppressed
  pane cannot build a backlog of due retries.
- A send that failed is not a delivery. The full text of orchestrator mail is
  not tried again, because a relay that did not confirm can have delivered it.
  The digest names that mail, also when it is a NOTE. A digest that failed is
  tried again after 5 min and not after 15 min.
- Only a redelivery that the pane took counts for the limit of 6. A busy pane
  and a failed send do not count. The count is in the memory of 1 courier, so a
  new courier starts at 0. The mail key keeps the NOTE at 1 for each mail.
- The courier acknowledges the mail of a role only when the registry is
  readable and has no file for the role (`Mailbox::registrations`). While the
  registry or the file of the role is not readable, the mail waits.
- A mail file that does not parse goes to `damaged/` beside `pending/`, and the
  orchestrator gets 1 NOTE with its path. A file that the system cannot read
  stays in `pending/`, with the same NOTE. The other mail is delivered.
- `mail::needs_login` reads only the newest message of the screen. A login
  error above a newer message, or a message that quotes it, stops no mail.
  After a login in another terminal the error stays the newest message, so
  delivery waits until the orchestrator pane prints something new.
