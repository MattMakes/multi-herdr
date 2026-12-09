# fix-V14: plain-mode handoff needs an operator approval of the exact draft bytes (R12-F3)

Task T-138 (G14). Branch `fleet/recreate-T138-g14-in-plain-mode-handoff-needs-an`, from `fleet/recreate`. Test file
`HL` is `tests/skills/app-recreate/test_handoff_leakage.py`, class `PlainApprovalTest`. Each refusal test failed
before the change: handoff exited 0 and published the draft, and `status` had no `drafts` key.

## Rows

| Finding | Before | Now |
| --- | --- | --- |
| R12-F3 | partly fixed: fleet handoff checked the sanitizer claim and draft digest; plain mode trusted the draft's own `review` field | fixed. In plain mode `app_handoff._not_sanitized` calls `_operator_problem`, which needs the pair (unit, SHA-256 of the draft bytes) in `O/draft-approvals.json`. Fleet mode keeps the sanitizer check without change. Tests: `HL::PlainApprovalTest::test_no_approval_file_is_rejected`, `test_an_approval_of_other_bytes_or_another_unit_is_rejected`, `test_a_draft_changed_after_the_approval_is_rejected`, `test_a_damaged_approval_file_is_a_refusal_with_its_reason` (10 sub-cases), `test_a_linked_approval_file_is_a_refusal`, `test_the_exact_approved_digest_publishes`, `test_status_prints_the_unit_and_digest_to_approve`. The fleet tests `FleetHandoffTest::*` still pass with the draft approved in O, so an operator approval does not replace the sanitizer in fleet mode. |

## The design

- File: `O/draft-approvals.json`, that is `<base>/operator/<task>/draft-approvals.json`, beside `toolchains.json`.
  Form: `{"approved": [{"unit": "<unit>", "sha256": "<64 lowercase hex>"}]}`.
- Read rules, the same as `app_scan.approved_public_names`: `authority.trusted` (no symlink in O, a regular file,
  no repeated JSON key); exactly 1 key `approved` with a list; each entry exactly `unit` and `sha256`; no repeated
  entry. A damaged file refuses each draft with `O/draft-approvals.json is damaged...` and its reason. No file means
  no approval. Handoff reads the file 1 time at each run, then compares the digest of the bytes that it publishes.
- Refusal: `<unit>: O/draft-approvals.json does not list {"unit": "<unit>", "sha256": "<digest>"}; the operator adds
  that entry to the approved list of <absolute path>`. The output cap of `evidence.escape` is 200 characters, so the
  absolute path is cut. The entry to copy is complete.
- `recreate status --task C` in plain mode prints `drafts`: `{"unit", "sha256", "approved"}` for each build unit
  that has `D/drafts/<unit>/spec.json`. `recreate next` does not print it. In fleet mode `status` has no `drafts`.

## Fixtures changed

5 fixtures, plus 1 shared helper `approve_drafts` in `tests/skills/app-recreate/base.py` (orchestrator approved):
`HL::HandoffCase.draft` (approves each draft it writes; `unapproved` writes without approval),
`HL::test_spec_too_large_after_formatting_is_not_published`, `test_e2e_pipeline.PipelineCase.hand_off` and the
handoff in its `select` test, `test_export_incremental` `build`, `test_gate2_isolation.Gate2Case.setUp`. The fleet
role path of `test_e2e_pipeline` and `test_parallel_roles` needs no change. Parallel runner: 1183 tests pass (1176
before, plus 7 new).

## Found and not corrected

- `SKILL_INTAKE_MODE` is chosen by the caller. The fleet controller `app-recreator` can set it to `plain` in its pane.
  Before this change, that skipped the sanitizer check on a fleet task. Now the plain path needs
  `O/draft-approvals.json`, and `teammates/app-recreator.md` denies writes to O, so no bypass remains. A fleet task
  run in plain mode still accepts an operator approval in place of the sanitizer claim. This is by design of the
  orchestrator, but nothing ties a task to the mode that created it.
- `teammates/app-recreator.md` lists `O/public-names.json` and `O/toolchains.json` as operator files, but not
  `O/draft-approvals.json`. The controller runs in fleet mode, where the file has no effect, so I left it.
- In plain mode the `status` board has no role ledger, so each unit stays `pending` with the next step
  `spawn-analyst`, and `spawn` refuses in plain mode. The `drafts` key is the only plain-mode draft state.
- `status` does not report a damaged `O/draft-approvals.json`. Each row then shows `approved: false`, and handoff
  prints the reason.

## Counts

Rows: 1. fixed: 1.
