# Working protocol for `ddd-*` step workers

> **Toolchain:** every command is one Node CLI (Node 18 or newer, nothing to install). Resolve its
> path once with `horch skills path ddd-orchestrate --script scripts/bin/ddd.mjs`; `ddd <cmd>` below
> is `node <that path> <cmd>`, shortened. Run `ddd --help` for the full list and `ddd <cmd> --help`
> for a command's flags. Read the other references with
> `horch skills read ddd-orchestrate references/<file>.md`.

Every DDD step is, in the original process, a workshop: people with domain knowledge stand at a
wall and argue with sticky notes. In a horch fleet the wall is a Markdown file, the sticky notes are
JSON ids, and the humans are reached through the orchestrator at the two DDD gates. This file
defines how each step worker runs its step so all ten behave the same way and the orchestrator can
chain them through the task ledger.

## 0. Resolve the workspace and mode first

1. Find the DDD folder: the path in your ticket > `ddd_dir` in an existing `ddd/manifest.json` > `./ddd`.
   Print the absolute path. If there is no manifest (step 1 only), create one with
   `ddd init --dir <ddd-dir> --project <slug> --mode auto …`, inferring the project name and scale
   from the repository and the brief in your ticket.
2. The mode is always `auto`. A step worker never asks the operator a question and never waits for
   an answer. Questions travel as `open_questions[]` and `decisions[]` in the step JSON, and the
   orchestrator presents them at the next DDD gate.
3. Read `depth` from the manifest (`light` | `standard` | `deep`) and size the work to it.
4. Check that the predecessor artifact exists (`inputs` for your step per `artifact-contract.md`).
   - Missing → stop. Report the missing step to the orchestrator with `horch tell`. Do not run
     another step's work yourself: the task ledger orders the steps.
   - Present but `stale` (per `ddd validate --status`) → report it to the orchestrator and continue
     only when your ticket says to.

## 1. Gather inputs before drafting

Read, in this order, and list what you read in the artifact's `inputs`:

1. The predecessor step JSON (the chain) and `ddd/glossary.md` if present — including every
   `notes_for_downstream[]` entry in *any* step whose `for` names your step (contract §3;
   `ddd validate --status` prints them, and your ticket repeats them). Pass-through notes are not
   re-emitted; only sharpened ones are.
2. `manifest.sources` and obvious project knowledge: `README*`, `CONTEXT.md`, `docs/`, `brainstorm/`,
   ADRs, existing schemas/migrations, API specs, and — for brownfield — the code's module names.
   Existing vocabulary in the repo is evidence for the ubiquitous language; do not invent synonyms.
3. Anything the ticket quotes or points at, including decision analyses under `<ddd-dir>/decisions/`.

## 2. Draft, then record every guess

Proceed on the most reasonable interpretation and make every guess visible:

- Every inference that a domain expert might overturn goes in `assumptions[]` with a confidence.
- Every question you would have asked goes in `open_questions[]` with `blocking: true|false`.
- Prefer the conservative option when a boundary is ambiguous (fewer, larger contexts; a modular
  monolith before services; supporting rather than core when in doubt). It is cheaper for a human
  to split later than to merge.
- Print short status lines for the three checkpoints (inputs read, sections drafted, what you are
  about to record) so a reader of the transcript can follow.
- **A foundational choice nothing upstream states is a blocking question, not an assumption.** If a
  step has to invent something cross-cutting — the implementation language, the framework, the
  datastore, the cloud — it must go in `open_questions[]` with `blocking: true`, and the artifact
  must stay neutral about it. The failure mode is specific and expensive: a plausible-looking
  inference gets recorded at `high` confidence and then baked into every module path, port name and
  test name in the artifact, so overturning it means rewriting the step rather than editing a field.
  A real run inferred "the platform is C#" from a document that said the opposite, and every path in
  the implementation plan carried it. Being unable to name the language is not a failure of the
  step; naming the wrong one silently is.
- **Be honest about `blocking`.** Across one nine-step upstream run only 1 of 92 open questions was
  flagged blocking, which told the reader nothing. `blocking: true` means *a later step or the build
  cannot proceed correctly until a human answers this*, not *this would be nice to confirm*. Two or
  three real blockers a human can act on beat ninety they will skim past. A step that has one stays
  `draft` (section 4) — `ddd validate` errors on `done` with an unanswered blocking question.

## 3. Hard decisions: open a decision for the strategist

Some calls cannot be read off an upstream artifact. They have to be argued: where a boundary goes,
whether two contexts merge, core vs supporting, build vs buy, how many deployables, sync vs async,
which context owns an invariant, whether a question is really `blocking`, and above all anything
cross-cutting that nothing upstream states.

Do not decide those alone and do not wait for an analysis. Record an open `decisions[]` entry in
your step JSON (artifact-contract.md §3): the question in one sentence, its `kind`, and the options
you can see, each with its pros, cons and risks. Leave `chosen` out. Record the provisional call the
step needs to finish as an `assumptions[]` entry (or a `blocking: true` `open_questions[]` entry when
a human must answer first) and link it from `records.assumption` or `records.open_question`.

After your step lands, the orchestrator queues 1 `ddd-decision-strategist` task for each open
decision. The strategist writes `<ddd-dir>/decisions/<decision-id>.md`: three real options with
cited pros and cons, the hidden risks, one recommendation with the strongest argument against it,
and three questions that would change it. The orchestrator shows that analysis to the operator at
the next DDD gate, or passes it into the ticket of the next dependent step after DDD Gate 2.

Open a decision when:
- the step must invent something foundational (language, framework, datastore, cloud) - **always**
- two or more defensible answers exist and the artifacts do not settle it
- a decision would overturn an upstream note or a canvas `business_decisions` rule
- you are about to merge, split, or move a boundary

Do not open one for something an artifact already answers, for formatting, or to re-open a decision
an approved `docs/` record has already settled.

When a ticket hands you a strategist analysis or an operator choice, complete the decision: add
`chosen`, `confidence`, `rationale` and `would_flip_if`, and set `made_by` to `strategist` when you
take its recommendation, `user` when the operator chose at a gate, `step` when you decided alone.

Before you choose between options that differ in shape (a boundary, a topology, an integration or
a message flow), draw them. Write one diagram spec per option at
`<ddd-dir>/<NN-step>/decisions/<Did>-<opt>.json` (a type suffix such as `D1-C.sequence.json` is
fine) and point `options[].diagram` at it (project-relative, `ddd/03-decompose/decisions/D1-A.json`).
A spec is JSON in the `ddd-diagram-spec` format: `{ "format": "ddd-diagram-spec", "version": 1,
"id": "<diagram id>", "kind": "architecture" | "sequence", "title": "Option A: …", "graph": { "nodes":
[{ "id", "label", "sublabel", "kind" }], "edges": [{ "id", "from", "to", "label", "kind" }], "groups":
[] } }`. The quickest way to one is to copy a generated spec from `<ddd-dir>/diagrams/` and edit it;
every diagram generator's `spec()` output has the same shape. Then run
`ddd decision render <ddd-dir> <Did>` (`<step>:<Did>`, for example `organise:D1`, when two steps
reuse an id): it draws every option side by side, a card per option, into
`ddd/diagrams/decisions/<Did>.svg` (`<step>-<Did>.svg` for the qualified form) plus
`ddd/diagrams/decisions/<Did>.png` when a local Chrome is found. If that `.png` exists, read it
before choosing; without Chrome the SVG is still on the review page and the JSON is still the truth.
`ddd validate` warns when an `options[].diagram` path does not exist.

The same rule holds for the step's own diagrams. Every `ddd mark` rebuilds `<ddd-dir>/review.html`
and `<ddd-dir>/diagrams/` (`context-map`, `core-domain-chart`, `flow-<id>`, `teams-deployables`,
`c4-context`, `aggregates-<context>`, `event-storm`, as SVG always and PNG when Chrome is found);
`ddd review <ddd-dir>` rebuilds them on demand. Before you settle your step's shape, read the PNG
for your step if it exists. Diagrams keep their layout from run to run
(`diagrams/<id>.layout.json`); `ddd review <ddd-dir> --relayout` starts the layout afresh.

## 4. Write artifacts and close the step

0. Write `plain_words` (envelope, §3) — the step in language someone outside the domain can check.
   Four short strings: `what` this step did, what it `decided`, what it `assumed`, and what is
   `riskiest` if that assumption is wrong. Write it **last**, from the finished artifact. Rules:
   short sentences, common words, one idea per sentence; gloss any term the first time ("bounded
   context - the slice of the system where one word keeps one meaning"); give numbers where there
   are numbers; no hedging. Hyphens, not em dashes.
   This is not decoration. These artifacts are dense by design, and a reviewer who cannot read them
   cannot catch what they got wrong. Four honest sentences per step is the cheapest way to put the
   operator back in the loop at a gate. Say the uncomfortable thing plainly: "we guessed the
   language" beats "language selection pending confirmation".
1. Write the Markdown artifact(s) and the step JSON exactly where `artifact-contract.md` says.
   Update `ddd/glossary.md` if your step touches vocabulary (discover seeds it; define refines it;
   any step may add a term it had to coin — mark those as assumptions).
   A context task of steps 8, 9 or 10 writes only `<NN-step>/contexts/<ctx>.json` (and optionally
   `<ctx>.md`) and touches neither the step JSON nor `manifest.json`.
2. Validate: `ddd validate <ddd-dir> --step <step>` (a context task:
   `ddd <step> check-context <ddd-dir> --context <ctx>`). Fix errors before closing; warnings go
   into the final summary.
3. Mark the step (not a context task): `ddd mark --dir <ddd-dir> <step> done --mode auto`.
   Do not pass `--artifacts` or `--open-questions` — the command derives both from the step folder and its JSON.
   `mark` then rebuilds `<ddd-dir>/review.html` and `<ddd-dir>/diagrams/` (a `review:` line on stderr says so;
   a render problem is reported there and never changes the exit code).
   Use `draft` instead of `done` when blocking questions remain.
4. Commit the step's files and finish the task through the task ledger. The summary says the
   absolute paths written, the 3–6 most important findings (e.g. "4 bounded contexts; `billing` is
   generic — buy"), the open questions and decisions, and the validation result. The orchestrator
   picks the next step.

## 5. Tone and judgement

- Prefer fewer, sharper artifacts over exhaustive ones. A `light` run of a step should fit on a
  screen; a `deep` run should still not repeat itself.
- Name things in the domain's language, never in technical jargon (`order-placed`, not `order-created-event`).
- When the same word means different things to different people, that is a finding (a boundary),
  not a problem to smooth over.
- When you are unsure whether something belongs in this step or the next, put it in this step's
  `open_questions` or `hotspots` and move on — the chain will pick it up.
