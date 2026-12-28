# Spec: operator review page (`horch review`)

## Problem Statement

When the fleet turns an operator's rough idea into a spec (`docs/specs/<slug>.md`) or a ticket map (`docs/tickets/<slug>/MAP.md`), the orchestrator stops at the review gate before the next step (`docs/specs/task-ledger.md` section 5.5b). The operator must read the file, mark passages, decide the open questions, and tell the orchestrator what happens next.

Chat prose has no line anchors, and a long spec is hard to judge in 1 pass. The operator needs a guided reading of the file, notes anchored to line ranges, a place to answer each open question, and 1 clear verdict. Third-party annotation tools, browser extensions and external packages are not allowed on the operator machine (`docs/specs/external-imports.md`, D1 and D2). A review inside a worker pane would stall the worker until the watchdog reaps it.

## Solution

`horch review <FILE>` serves a local review page from the `horch` binary ([ADR 0229](../adr/0229-horch-review-serves-a-local-review-page.md)). It reuses the HTTP and security layer of the telemetry server (`crates/horch/src/cmd/telemetry/server/`) and embeds its assets from `crates/horch/review-ui/`. It adds no crate, starts no background service, and replaces the terminal review UI: `ratatui` and `crossterm` are gone from `crates/horch`.

The operator's flow:

1. **Open.** The orchestrator prints `horch review docs/specs/<slug>.md` or `horch review docs/tickets/<slug>/MAP.md`. The operator runs it in a herdr pane. It prints the page address and opens the default browser.
2. **Walk.** The page shows the file as a list of steps from its walkthrough sidecar (`<stem>.walk.yaml` or `<stem>.walk.json` beside the file). With no sidecar, it makes 1 step per `## ` heading. Each step shows its lead, its body, the lines it refers to, its decisions and its keep or drop lists.
3. **Annotate.** On any line or line range of the document, the operator adds a note of kind `change`, `question` or `delete`. On each step, the operator can add a comment, answer the decisions, set each list item to keep, later or drop, and mark the step as read.
4. **Ask.** When the operator needs an answer before deciding, the page sends the question to the orchestrator as mail. The orchestrator answers with `horch review answer <id> "<text>"`, and the answer shows on the page.
5. **Send.** The last step, "Check and send", lists the comments and the choices and asks for 1 verdict: approve, revise or stop. Sending writes `ai_docs/plans/<slug>/review-<target>-<n>.md` and mails the orchestrator 1 line from `operator`.

## User Stories

1. As an operator, I want `horch review <FILE>` to serve its page only on `127.0.0.1` from the `horch` binary, so that I review with no third-party tool and no network access.
2. As an operator, I want `horch review docs/specs/retry-limit.md` to infer target `spec` and slug `retry-limit`, also from a subfolder or an absolute path inside the repository, so that I type only the file.
3. As an operator, I want `docs/tickets/<slug>/MAP.md`, `docs/tickets/<slug>/<file>.md` and `ai_docs/plans/<slug>/<file>.md` to infer the slug and the target, so that a ticket map needs only its path.
4. As an operator, I want `--slug <slug>` and `--target spec|map` to override the inferred values, and a file outside the repository to keep the path I gave, so that a file at another path still works.
5. As an operator, I want a missing file or a path that names no slug or target to fail at once with an error that names `--slug <slug>` or `--target spec|map`, and a slug never to leave the plans folder, so that notes never land in an ambiguous place.
6. As an operator, I want each review to take round `<n>` = 1 more than the highest existing `review-<target>-<k>.md`, and a round claimed by another writer to move to the next one, so that no review overwrites another.
7. As an operator, I want the page to show the reviewed path, the slug, the target and the round, so that I know which gate I record.
8. As an operator, I want the document shown with 1-based line numbers and a search box, so that I can find and anchor any passage.
9. As a spec or ticket writer, I want to write a walkthrough sidecar of steps, decisions and lists, and `horch review check <FILE>` to validate it, so that the operator reads the file in the order I chose.
10. As an operator, I want to add a note to a single line or to a range, given in either order, so that I target the exact passage.
11. As an operator, I want each note to have a kind (`change`, `question` or `delete`) and a text, so that the writer knows what to do with it.
12. As an operator, I want each decision of a step to show its options with the recommended one marked, and each list to offer keep, later or drop, so that I answer open questions with 1 click.
13. As an operator, I want each note to quote the start of its first line, at most 80 characters, so that the notes file stays readable after the document changes.
14. As an operator, I want to ask the orchestrator a question from a step and see the answer on the page, so that I can decide without leaving the page.
15. As an operator, I want my draft kept in the browser and saved to disk, so that a reload or a closed tab loses nothing.
16. As an operator, I want to mark a step as read, so that the orchestrator knows which parts I checked.
17. As an operator, I want a "Check and send" step that lists my comments and choices and names any unread step, so that I see the review before it goes out.
18. As an operator, I want 3 verdicts, "Approve and start", "Change it and show me again" and "Stop here", so that the orchestrator gets 1 unambiguous next action.
19. As an orchestrator, I want notes numbered `N1`, `N2`, ... by start line, then end line, then insertion order, so that the notes file reads from the top of the document down.
20. As an operator, I want the page to refuse a send when the document changed on disk since the page loaded, so that my notes never point at lines that moved.
21. As an operator, I want the server to accept only requests with the right Host, the right Origin, the page token and the review header, with a body of at most 64 KiB, so that another page or process cannot write my review. The token comes only from a link that works 1 time.
22. As an operator, I want `--no-open` to print the link without a browser and `--port <PORT>` to pick the port, so that I can open the page myself.
23. As an orchestrator, I want `horch review answer <id> "<text>"` to find the only active review of the repository, and to need `--slug` and `--target` when 2 or more are active, so that an answer reaches the right page.
24. As an orchestrator, I want an unknown question id to fail with the list of known ids, and a sent review to accept no more answers, so that an answer never goes to a closed review.
25. As an orchestrator, I want each page question to reach me as 1 mail line that names the id, the slug, the target, the step and the exact `horch review answer` command, so that I can answer without a lookup.
26. As an orchestrator, I want the notes file to carry a `Next:` line, the step id of each note, a `## Directions` section and a `## Steps marked as read` section, so that I act on the review without reading the page.
27. As an orchestrator, I want the notes file to follow the contract of `docs/specs/task-ledger.md` section 5.5b byte for byte, so that every reader parses it the same way.
28. As an operator, I want `Blob:` to be the git blob SHA-1 of the reviewed bytes, computed in pure Rust, so that an uncommitted file gets an accurate hash with no `git` process.
29. As an orchestrator, I want 1 mail line from `operator`, `[operator] NOTE: Review <target> round <n> is <result>: <path>`, after the send, so that I learn of the result at once. When the mail cannot go out, the page says so and the notes file stays written.
30. As a developer, I want the notes writer, the resolver, the blob hash, the walkthrough checks and the review store to be pure or file-only functions in `horch-core`, the server to be tested over real local sockets, and the page to be tested in a browser harness, so that every behavior is tested with no TTY and no network.

## Implementation Decisions

### 1. Where the code lives

- `crates/horch-core/src/review/`: `notes.rs` (the data model and `format_notes_file`), `resolve.rs` (slug, target, round and notes path), `blob.rs` (git blob SHA-1), `walk.rs` (the walkthrough schema, its checks and the heading fallback) and `store.rs` (draft, thread and sent state).
- `crates/horch/src/cmd/review/`: `mod.rs` (the CLI and the notice line), `server.rs` (the HTTP routes), `assets.rs` (the embedded page), `check.rs` (`horch review check`) and `answer.rs` (`horch review answer`).
- `crates/horch/review-ui/`: the page. `index.html`, `.js` and `.css` files only, embedded with `include_bytes!`. The rules are in `crates/horch/AGENTS.md`.

### 2. Command line

```
horch review <FILE> [--slug <SLUG>] [--target <spec|map>] [--no-open] [--port <PORT>]
horch review check <FILE>
horch review answer <ID> <TEXT> [--slug <SLUG>] [--target <spec|map>]
```

- `horch review <FILE>` binds `127.0.0.1` on `--port` or a free port, opens the browser at `http://127.0.0.1:<port>/#key=<key>`, and serves until the process ends. The key opens the page for writing 1 time. The command prints the address without the key. With `--no-open`, or when the browser does not start, it prints the link with the key.
- Slug inference: `docs/specs/<slug>.md`, `docs/tickets/<slug>/...` and `ai_docs/plans/<slug>/...`. A slug matches `[A-Za-z0-9._-]+`.
- Target inference: a path under `docs/specs/` or a file name ending in `spec.md` gives `spec`. A path under `docs/tickets/` or the file name `MAP.md` gives `map`.
- `horch review check <FILE>` validates the sidecar of FILE and prints `<sidecar>: valid, <n> step(s)`. It exits 1 on a missing sidecar, naming both paths, and on any problem, listing every problem.
- `horch review answer` prints `Answered <id> of review <slug>-<target>: <text>`.

### 3. Walkthrough sidecar

- `schema_version: 1`, `title` and `steps`. No other key is allowed at any level.
- A step: `id`, `title`, and optional `lead`, `body`, `spec_refs`, `decisions` and `lists`. `body` is Markdown text or a list of blocks `{prose}`, `{before, after}` or `{code}`.
- `spec_refs`: headings or ids of the document, or a range such as `FU-A01..FU-A07`. Each must be in the document.
- A decision: `id`, `title`, optional `why`, and `options` of `id`, `label`, optional `summary` and optional `recommended: true`. At most 1 option is recommended.
- A list: `id`, optional `title`, kind `keep_drop` or `keep_later_drop`, and items of `id`, `label`, and optional `summary`, `default`, `used_by` and `detail`. `later` is allowed only in `keep_later_drop`.
- Step, decision and list ids are unique. Option ids are unique in their decision, item ids in their list.

### 4. HTTP routes

| method and path | does |
|---|---|
| `GET /` | the page, with the address in a `<meta>` tag and no token |
| `GET /assets/<file>` | an embedded asset; a path with `..` is not found |
| `GET /api/state` | the document, its blob, target, slug, round, walkthrough, draft, thread and sent state |
| `GET /api/thread` | the question thread and the current blob; the page polls it |
| `POST /api/unlock` | take the key of the link 1 time and answer the page token |
| `POST /api/draft` | save the draft JSON object |
| `POST /api/ask` | add a question to the thread and mail the orchestrator |
| `POST /api/submit` | write the notes file, record the send and mail the orchestrator |

- Every request needs a `Host` of `127.0.0.1` or `localhost` with the server port, or gets 403.
- Every POST also needs `X-Horch-Review: 1`, the page `Origin` and the page token in `X-Horch-Token`, or gets 403. `POST /api/unlock` needs no token: a wrong or used key gets 403, and a body with no key gets 400. A body over 64 KiB gets 413.
- The page keeps the token in memory only. With no token, for example after a reload, it only reads, and it names the way back: run the same `horch review` command again. When the document changed or the review was sent elsewhere, the button `Load again` loads the state in place and keeps the token.
- The page response carries the telemetry Content-Security-Policy, which also refuses a frame. Every response carries `X-Content-Type-Options: nosniff`.
- A submit whose `blob` differs from the file on disk gets 409 `the document changed on disk; reload the page`.
- A note outside the document, a kind other than `change`, `question` or `delete`, and a verdict other than `approve`, `revise` or `stop` get 400.
- When every connection slot is taken, a new connection gets 503.

### 5. Review state

`<state root>/review/<repo name>-<12 hex of the repo path hash>/<slug>-<target>/` holds `draft.json`, `thread.json` and `sent.json`. A thread write takes a directory lock. A review is active while its folder exists and `sent.json` does not. Question ids are `q1`, `q2`, ... in order.

### 6. Notes file and mail

- The verdict sets `Result:` and `Next:` as the table in `docs/specs/task-ledger.md` section 5.5b shows: approve with no notes is `approved`, approve with notes and revise are `annotated`, stop is `dismissed`.
- The file is written with `fsx::create_immutable` at mode 0644. A round that exists with other bytes moves to the next round.
- After the write, the server mails `[operator] NOTE: Review <target> round <n> is <result>: <path>` to `orchestrator` with `tell_as`. A page question mails `[operator] NOTE: Review page question <id> (<slug>/<target>, step: <step>): <text> -- Answer on the page with: horch review answer <id> "<answer>" --slug <slug> --target <target>`.
- When the mail fails, the reply has `ok: false` and the page tells the operator to type `review sent` in the terminal. The notes file stays written.

## Testing Decisions

- `horch-core` unit tests cover the notes format against the example of task-ledger section 5.5b, the quote rules, note ordering, the `Next:` lines, the step tags, `## Directions` and `## Steps marked as read`, the resolver, the round choice and the blob hash against `git hash-object`.
- `horch-core` tests cover the walkthrough schema, every problem kind of the checks, the heading fallback, and the store's ask, answer, draft and sent states.
- `crates/horch/src/cmd/review/server.rs` tests start the server on a free port and send raw HTTP requests: the Host, Origin, key, token and header checks, the body limit, the 409 on a changed document, the written notes file and the mail lines.
- `check.rs` and `answer.rs` tests cover the verdict lines, the missing sidecar, the only-active-review inference and its errors.
- `crates/horch/ui-tests/` holds the browser tests of the page: escaping, the Content-Security-Policy, and the draft, ask and send states.
- Code carries no comments (ADR 0004).

## Out of Scope

- Any server address other than `127.0.0.1`, any WebSocket, and any process that outlives the `horch review` command.
- Any third-party binary, plugin or npm package (`docs/specs/external-imports.md` D1).
- An interactive review inside a worker pane.
- A diff of 2 revisions of the reviewed file.
- Code review of a diff or a pull request (the `code-sweep` finish step does that).
- A change to the task ledger schema: the result lives in the notes file and `decisions.md`.

## Further Notes

- This spec has no requirement table. The tests carry the user story numbers that they cover, for example `story_27_notes_file_equals_the_example_of_the_contract`.
