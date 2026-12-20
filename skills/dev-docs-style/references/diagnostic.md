# Diagnostic, score and ship verdict

## The 10 checks

Judge each check across the full page. A check passes only when no part of
the page fails it. When a check has no target on the page (for example, the
steps check on a page without steps), it passes.

| # | Check | Main rules |
|---|-------|------------|
| 1 | The opening names the reader and the outcome before anything else | R1, R3 |
| 2 | The page is one type, and the type suits the reader's question | R2 |
| 3 | Every fact is confirmed; a `TODO(verify)` marker fails the check | R5 |
| 4 | The headings, read on their own, work as a table of contents | S1, S2, S3 |
| 5 | Steps are numbered imperatives, with the condition first | P2, W1 |
| 6 | Every sample is introduced, and every placeholder is explained | P8, P11 |
| 7 | Voice: "you", active, present tense, no filler or difficulty words | V1 to V5 |
| 8 | Each link, image, table and cross-reference meets accessibility needs | S6, S8, S9, S10 |
| 9 | Nothing in the text will read as stale after a later release | V8 |
| 10 | `[EN]` terms, serial comma, contractions, spelling | W8, S12, V10 |

On a page that is not in English, check 10 passes automatically.

## Score

The score is how many checks passed, from 0 to 10. Each check is worth 1
whole point. There are no fractions.

The band is advice for the style work only. It never decides release: the
ship verdict below does.

| Score | Band | Plan |
|-------|------|------|
| 9 or 10 | Finish | Fix the failed check, if any. Keep the structure and the words. |
| 7 or 8 | Polish | Edit words and voice. Keep the structure. |
| 5 or 6 | Restructure | Reorganize the sections first, then edit once more. |
| 0 to 4 | Rewrite | Start again from the page-type skeleton in `doc-types.md`. |

A and N findings leave the score unchanged. They feed the ship verdict and
the plan.

## Ship verdict

Report it on its own, beside the score, in every mode (audit, improve and
write):

- 1 or more Blocking findings: `Shippable: no`, at any score.
- 0 Blocking findings: `Shippable: yes`, also at a low score.
