# Live check: the workflow editor and named workflows

This check proves 3 claims with the built `horch`:

1. A person builds a workflow in the browser, saves it, reloads it and sees the same picture.
2. A real orchestrator that gets only `run the <name> workflow` runs it to the end, with the parallel steps and the joins in the right order.
3. A real orchestrator that gets the request in other words finds the workflow, and does not start it for a request that it does not fit.

No script in `scripts/live/` runs it. Run it by hand, with the steps below.

WARNING: claims 2 and 3 start real orchestrators on the Claude subscription. They cost tokens. Never set `ANTHROPIC_API_KEY`.

## What it needs

- `cargo build --workspace --bins`
- `claude` with a claude.ai login, `herdr`, `git`, `python3`
- A headless Chrome (`horch browser endpoint`) and `ffmpeg` for the video
- A scratch project with its own `HORCH_LEDGER_DB`, `HORCH_STATE_DIR`, `HORCH_DATA_DIR`, `HERDR_SESSION` and ports. `scripts/live/workflow/runfolder.py` makes them. Keep the folder under `.worktrees/_scratch/`.

## How to run

1. Start `horch telemetry` with the scratch environment.
2. Run `horch telemetry open` and open the page. Go to `Workflows`.
3. Build a graph with a 1:many, a many:1 and a many:many part. Name it, save it, reload the page and compare.
4. Run `horch workflow list` and `horch workflow check <id>`: the source is `yours`, with 0 problems.
5. Start a fleet with the same environment (`horch fleet`). Type `run the <name> workflow` and nothing else.
6. Compare the tasks of the ledger with the graph: 1 task per node, blockers equal to the links, work times of parallel nodes that overlap.
7. For claim 3, start 1 new fleet per request. Stop it at the first `horch workflow plan`, `horch ledger task` or `add-map`.

## Results

### 2026-12-29, build `a46eb8c71`

The test workflow is `Pre-merge check`: 5 nodes (`document`, `code-review`, `security-review`, `document`, `handoff`), 6 links, every node with the teammate `sonnet-sketch`. The orchestrator model is `opus`.

| claim | result |
|---|---|
| 1: build, save, reload | PASS. 5 nodes and 6 links, the same node places and wire paths after the reload. The link that closes a cycle was refused. No console error |
| 2: run by name | PASS. 5 tasks in 2 minutes. Blockers equal the links. The 2 reviews overlapped, and the 2 last steps overlapped |
| 3: other words | PASS. 3 of 3 requests took the workflow after `horch workflow list`, in 9 to 14 s. 2 of 2 other requests did not start it |

Limits:

- The reports of a named workflow are in `ai_docs/plans/<slug>/` of the project. They are not committed to the run branch.
- The orchestrator also queued 1 task of its own for a review finding, and said that it is not part of the workflow.
- Claim 3 ran with 1 named workflow. No orchestrator needed `horch workflow search`.
- A dot that shows the pointer was added to the page for the video. The teammate list got the focus by script.

### 2026-12-29, build `53f565c6c`

Claim 1 only, after the repairs of the design review, at 1600 x 1000.

| claim | result |
|---|---|
| 1: build, save, reload | PASS. The same rules as above. A wire dropped on empty canvas offered `security-review` after `code-review`, and `horch workflow list` shows the workflow as `yours` |

Limit: after `Fit` in the read-only view, the zoom control covers the lower corner of the last node.
