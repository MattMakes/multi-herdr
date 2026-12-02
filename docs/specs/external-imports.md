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

## Evidence

The research reports are in `ai_docs/reports/external-imports/` (gitignored, in the main checkout).
