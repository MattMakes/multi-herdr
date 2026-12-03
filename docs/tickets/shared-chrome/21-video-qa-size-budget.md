# 21: Bring the `video-qa` skill back under the bundled size budget

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes
**Kind:** fix
**Review:** light
**Check:** `cargo test -p horch-core --test skills_catalog && node skills/video-qa/scripts/text_audit.mjs --self-test`
**Own:** `skills/video-qa/`
**Do not touch:** `crates/horch-core/tests/skills_catalog.rs`, `crates/horch-core/src/skills/`

## Goal

The test `skills_bundled_size_budget` must pass on the run branch. Today the folder
`skills/video-qa/` is 168114 bytes. The limit `MAX_SKILL_DIR_BYTES` is 163840 bytes. Remove at
least 4274 bytes with no loss of behaviour.

## Facts

- On `main` the folder is 163749 bytes: 91 bytes below the limit.
- Task T-14 (commits `42e214d9`, `c6293d9f`) added about 4365 bytes to
  `skills/video-qa/scripts/text_audit.mjs`: the lock of `horch browser run-exclusive --hold`,
  signal cleanup of the dedicated Chrome, and self-test checks.
- `video-qa` is not a copied skill. `budget_exempt` does not apply to it.
- Tasks T-20, T-21 and T-22 cannot finish while this test fails.

## Steps

1. Run the Check. Record the size and the failing assert.
2. Make the T-14 additions in `text_audit.mjs` smaller. Keep each behaviour and each self-test
   check of T-14. Look for repeated code that 1 function can do.
3. If step 2 does not remove 4274 bytes, remove code or text in `skills/video-qa/` that has no
   caller or that repeats other text in the same skill. Give the evidence for each removal (a
   search that shows no caller, or the 2 places that repeat).
4. Do not remove a rule, a check or a number from `SKILL.md` or `references/`. Do not minify. Do
   not shorten names to save bytes. Code must stay readable.
5. Run the Check 1 time. Run `horch ledger complexity`.
6. Commit. Run `horch ledger finish` in the foreground.
7. If you cannot reach the limit under these rules, stop. Send a QUESTION with the bytes you can
   remove and what the remaining bytes would cost.

## Out of scope

- Do not change the limit or the test. Do not add an exemption.
- Add no code comments.

## Done when

- The Check passes: the `text_audit.mjs` self-test has the same count of checks as before, and
  `skills_bundled_size_budget` passes.
- The done report gives the folder size before and after, and the evidence for each removal.
