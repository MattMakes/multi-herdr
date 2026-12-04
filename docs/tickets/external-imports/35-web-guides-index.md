# 35: Index and whole-skill check of web-platform-guides

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `skills/web-platform-guides/references/index.md`, `skills/web-platform-guides/SKILL.md`, `skills/web-platform-guides/scripts/`, `crates/horch-core/tests/skills_catalog.rs`

## Goal

`skills/web-platform-guides/references/index.md` lists each guide of the 17 category files, a script proves the index and the files agree, and the skill is correct as a whole.

## Context

- You are a CLEAN worker. Do not open the repository `GoogleChrome/modern-web-guidance`, its website or its npm package. You can read `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/plans/external-imports/web-guides-spec/` only for the "Coverage" sections (counts).
- Tickets 30 to 34 wrote `SKILL.md` and the category files. Expected total: 211 guides, less the guides that the specs left out.

## Steps

0. Do this first. T-34 landed a constant `BUDGET_EXEMPT` in `crates/horch-core/tests/skills_catalog.rs`, and T-32 landed the field `budget_exempt` for `web-platform-guides` in `skills/copied.json`. The field is the existing mechanism. Remove the constant and its use, so that the function `budget_exempt` reads only `skills/copied.json` as on `origin/main`. Check: `cargo test -p horch-core --test skills_catalog` passes and `git diff origin/main -- crates/horch-core/tests/skills_catalog.rs` shows no `BUDGET_EXEMPT`.
1. Write `skills/web-platform-guides/scripts/check_index.py` (python3 stdlib, no comments): it reads the `## <id>` headings of each category file, reads `index.md`, and exits 1 with a list if an id is in 1 place only, if an id is there 2 times, if a `See also` id does not exist, or if a file holds the text `npx` or a name from a deny list that you pass as arguments. Write `skills/web-platform-guides/scripts/test_check_index.py` with tests for each exit case. If the catalog test `skills_bundled_text_only` refuses a script, add the skill to `EXEMPT_FROM_TEXT_ONLY` as `design-system` is.
2. Write `index.md`: 1 table for each category, 1 row for each guide: id, the `Use when` sentence, file name. At the top, 10 lines on how to search.
3. Run the script with the deny list `modern-web-guidance GoogleChrome "Google Chrome" npx`. Fix each problem. For a `See also` id that does not exist, remove it or correct it.
4. Read 20 guides, taken from all 17 files. Check each against your own knowledge of the web platform: element, attribute, property and API names are real, and the example is valid. Correct errors. Record each correction in the DONE summary.
5. Update `SKILL.md` if the search steps changed. Keep it at 12288 bytes or less.
6. Run the Check line. Bless oracles if only they fail because of intended text, and read the diff.

## Constraints

- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes, and `python3 -I skills/web-platform-guides/scripts/check_index.py` with the deny list exits 0, and `python3 -I skills/web-platform-guides/scripts/test_check_index.py` passes.
- The DONE summary gives the count of guides for each category and the total.

## Report

Run `horch ledger finish`, then `horch ledger done`.
