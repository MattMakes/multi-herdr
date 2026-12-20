# 02: Document application recreation terms in `GLOSSARY.md`, write the 6 ADRs, and update `docs/specs/external-imports.md`

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `opus` · **Parallel:** yes
**Kind:** docs
**Review:** light
**Check:** `python3 scripts/comments/comment_lint.py check && python3 scripts/deadcode/dead_lint.py check && scripts/check-req-coverage.sh`
**Skills:** `document`
**Own:** `GLOSSARY.md`, `docs/adr/`, `docs/specs/external-imports.md`
**Do not touch:** `skills/`, `teammates/`, `crates/`, `tests/`, `scripts/`

Spec: `docs/specs/recreate.md` (Implementation Decision 2; Further Notes: Glossary updates and ADR candidates).

## Goal

Record the domain glossary terms, the 6 architectural decision records, and the external-imports policy updates (application-code clean-room recreation and the operator-approved Chrome exception to D1) so every builder and reviewer shares the exact vocabulary and rules.

## Requirements

- **Clean-room and supply-chain constraints**: This is a clean-room rewrite. Never read `/Users/mascott/projects/rea` or `/Users/mascott/projects/v1/multi-herdr/ai_docs/research/rea/`. Do not introduce any third-party library or external tool beyond the operator-approved Chrome exception.
- **`GLOSSARY.md` updates**: Add a dedicated section for application recreation terms (explicitly noting that `unit` here refers to 1 selected capability in a recreation run, distinct from a task-ledger `task`): **Capability**, **Capability list**, **Capability comparison**, **Outside app**, **Internal app**, **Observer**, **Scenario**, **Stand-in backend**, and **Unit**. Keep all existing sections and Avoid lists intact.
- **6 new ADRs in `docs/adr/`** (taking the next 6 free sequential numbers in `docs/adr/`, following `docs/adr/README.md` form: title stating the decision, 1–2 concise paragraphs, `## Consequences`, and 1 index entry per ADR in `docs/adr/README.md`):
  1. Similarity in application recreation is measured by capability, not by exact output.
  2. No third-party parser library; the recreation tool builds its own coarse import graph from its own standard-library tokenizer.
  3. Google Chrome is the only permitted third-party program, run as 1 shared instance with 1 isolated browser context and tab per worker through our own CDP client.
  4. Application recreation is a second bundled skill (`app-recreate`) on the shared intake library, not an expansion of `skill-intake`.
  5. Per-unit GATE 2 failure stops only the failed unit and blocks its transitive dependents while independent units continue.
  6. The copied-text gate combines multi-language n-gram overlap, identifier-normalized token similarity, consecutive identical line runs, and data-value runs.
- **`docs/specs/external-imports.md` update**: Add the application-code clean-room recreation rules (quarantine, sandboxed observation, GATE 1 capability selection, per-unit clean-room rebuild, copied-text gate, asset non-copying, external internal git repo export) and record the operator-approved Chrome exception to D1 (operator's already-installed Google Chrome, 1 shared instance, 1 isolated tab per worker, driven by our own CDP client). Do not leave any pending spec-todo placeholder.

## Steps

1. Inspect `docs/adr/` to confirm the next 6 free ADR numbers (expected `0199` through `0204`).
2. Add the application recreation section to `GLOSSARY.md` using the exact definitions from `docs/specs/recreate.md` Further Notes.
3. Write the 6 ADR files in `docs/adr/` and add their links to `docs/adr/README.md`.
4. Update `docs/specs/external-imports.md` with the application-code rules and the Chrome exception to D1.
5. Run the Check command to verify no broken spec tables, comments, or lints.

## Done when

`GLOSSARY.md` defines all 9 terms, all 6 ADRs exist in `docs/adr/` and are indexed in `docs/adr/README.md`, `docs/specs/external-imports.md` records the application-code rules and Chrome exception, and the Check passes.
