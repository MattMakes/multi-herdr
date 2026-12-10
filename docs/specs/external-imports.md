# Spec: external imports (plannotator, modern-web-guidance, Astryx)

## Operator decisions (2026-11-24)

- D1: No third-party app, binary, CLI or npm package runs in the fleet or on the operator machine. Never.
- D2: When a tool is necessary, the fleet builds it in this repository.
- D3: A source that has an owner comes in by clean-room rewrite. No source text and no source code is copied.
- D4: The 3 contradictions between fleet web rules and the modern web guidance are corrected. The fleet web rules follow the direction of the modern guidance.
- D5: All 3 projects come in.

## Clean-room rule for this run

- A contaminated worker reads the source and writes a behavior-only spec.
- A clean worker reads only the behavior-only spec and this repository. A clean worker never opens the source repository, its website or its package.
- Each ticket says if its worker is contaminated or clean.

## Units

1. plannotator: a spec gate with operator notes in `skills/orchestrate/SKILL.md` and the orchestrator briefing, and a revision mode for the 2 writers (ticket 01). A spec for a horch-native annotation tool (ticket 02). The build of that tool is a later run.
2. Astryx: a behavior-only method spec (ticket 03), then the method and a palette script in `skills/design-system/` (ticket 04).
3. modern-web-guidance: a clean-room import of the guide corpus by the `skill-importer` (ticket 05), then the alignment of the fleet web skills (ticket 06).

## Later operator decisions

The operator made these decisions after the first units landed. Where they differ from "Units" above, they apply.

- D6: Build the review tool in this run. `horch review` replaces the "later run" of unit 1 (ticket 20, spec `docs/specs/operator-review.md`).
- D7: Build the sandbox broker, so that a sandboxed worker's git writes go through its parent (tickets 21 to 25, 50 and 51; `docs/security/sandboxed-pane-horch-access.md`). The broker is not a security boundary against a worker with `horch_access: full`.
- D8: Import the guides by a 2-stage clean-room in this run. Contaminated workers write behavior-only specs (tickets 26 to 29), then clean workers write the skill `web-platform-guides` from those specs (tickets 30 to 35) and align the fleet web skills (ticket 36). This replaces the `skill-importer` import of unit 3 (tickets 05 and 06, cancelled).

## Application-code recreation

These rules apply to a clean-room recreation of an outside app. The full
design is `docs/specs/recreate.md`. A unit is 1 capability that the operator
selected. The sides are `C` (contaminated), `D` (drafts) and `K` (clean).
Data moves only from `C` to `D` to `K`.

1. Quarantine: the outside source stays read-only on `C`. Acquisition turns
   off git hooks, symlinks, submodules and LFS smudge.
2. Sandboxed observation: the outside app runs only inside an OS sandbox, with
   no external network by default and no credentials. If the host has no OS
   sandbox, the tool refuses to run the app. A live web origin is observed
   through Chrome, with an origin allowlist. Secrets are redacted from each
   observation.
3. GATE 1: the run stops before clean-side work. The operator reads the
   licences, decides to continue or stop, and marks each capability `build`,
   `later` or `never`.
4. Per-unit clean-room rebuild: each `build` capability gets a behavior-only
   spec with no source code, source paths or private identifiers. A public
   name crosses only when the operator lists it. A leakage scan checks the
   spec before it moves to `K`. The unit has a clean id, so
   no source folder name moves with it. Only the handoff of a spec and the
   publication of a sanitized stand-in bundle write to `K`. A clean worker
   never reads the outside source.
5. Copied-text gate: GATE 2 checks each unit for copied text
   ([ADR 0204](../adr/0204-the-copied-text-gate-combines-four-measures.md)).
6. Assets: the tool never copies an image, font, sound, video or product copy
   from the outside app. It writes an asset manifest for the operator.
7. Export: the passed units go to a new or existing internal git repository
   outside this repository. The export holds no third-party licence or notice
   file and has no dependency on the outside app. The tool never pushes.

## Exceptions to D1

The operator decided these 2 rules for application recreation:

- Chrome is the only third-party tool. The fleet can use the Google Chrome
  that the operator already installed, for web observation and for the
  Chrome-client tests. The tool runs only a Chrome at a Google Chrome install
  path. The fleet runs 1 shared instance with 1 isolated tab
  per worker. Our own Chrome DevTools Protocol (CDP) client drives it
  ([ADR 0201](../adr/0201-google-chrome-is-the-only-permitted-third-party-program.md)).
- A sandboxed stage on the contaminated side can run the outside app. The app
  is the subject of observation, not a tool (rule 2 above).

## Evidence

The research reports are in `ai_docs/reports/external-imports/` (gitignored, in the main checkout).
