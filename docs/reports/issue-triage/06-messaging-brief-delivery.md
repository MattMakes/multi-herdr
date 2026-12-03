# Issue triage 06: messaging brief and delivery

## #379 VALID

Worth fixing: no
Value: low
Effort: medium
Reason: The fix saves 2 duplicate fields in each brief but needs an operator cutoff release and drops compatibility with briefs and workers older than v0.2.0.

Evidence:

- `crates/horch-core/src/messaging/brief.rs:35-38` keeps the schema 1 fields `claude_bin` and `codex_bin`. `set_overrides` (`brief.rs:84-90`) writes them beside `bin_overrides`, and `overrides` (`brief.rs:74-82`) folds them back on read.
- Schema 2 came in commit `5348480a` (2026-10-02). `git tag --contains 5348480a` starts at `v0.2.0`, so every release from `v0.2.0` writes both forms.
- Briefs are files on disk: `crates/horch-core/src/messaging/mailbox.rs:320` reads them with `Brief::from_json`. A schema 1 brief from a `v0.1.x` release can still be read today.
- The issue body and the code name no cutoff release. The ticket forbids dropping support for older data without a stated removal condition that is true today.
- The e2e test `crates/horch-e2e/tests/brief.rs:64-68` asserts that a new brief still writes `claude_bin` ("a v1 worker still finds the claude override"). That is a tested compatibility contract.

Change: none.

Proposed fix: the operator picks a cutoff release. After it, step 1 marks `claude_bin` and `codex_bin` `skip_serializing` and changes `set_overrides` to set only `bin_overrides`. A later step deletes both fields, the fold in `overrides`, and the `schema_v1` read path. Size: about 40 lines across `brief.rs`, `execution/lifecycle.rs` (3 struct literals), `execution/service.rs`, `messaging/mailbox.rs` (tests), `tests/execution_plan.rs` and `horch-e2e/tests/brief.rs`. That is more than 20 lines outside **Own**. Risk: a worker binary older than `v0.2.0` loses its claude and codex overrides, and step 2 makes schema 1 briefs on disk unreadable.

## #380 INVALID

Evidence:

- The issue's main proposed fix is already in the code, and was in it at `877421c`. `send_line_with` first calls `ws.agent_prompt` (`crates/horch-core/src/messaging/delivery.rs:40-43`), the atomic herdr path that submits text and Enter in 1 write. It returns at once on success.
- The 2-call path runs only when `agent_prompt` fails, that is, when herdr finds no agent in the pane. On that path no submit signal exists: the atomic prompt is the signal, and it just failed. A herdr call that reports consumed input does not exist in this repository, and adding one is a herdr change.
- On the 2-call path, `pane_send_text` (`delivery.rs:53`) returns after herdr writes the text. Then `wait_for_tail` (`delivery.rs:63`, `delivery.rs:230-240`) polls the visible screen for the message tail for up to 15 s (`Timing::DEFAULT.tail_timeout`, `delivery.rs:21`). The blind settle (`delivery.rs:64-66`) runs only after that poll fails. The issue's scenario, Enter before the text lands, needs a pane that shows nothing of the text for 15 s plus the settle.
- When the tail is not seen, the code sends only 1 Enter (`delivery.rs:67-71`). The second Enter retry runs only when the text landed.
- The push budget bounds every wait (`before_enter`, `delivery.rs:77-79`), so the settle cannot overrun a `horch done` push. Tests: `a_typed_line_keeps_its_settle_inside_the_budget`, `slow_typing_still_presses_enter_inside_the_budget`.
- The remaining proposal, "report that case", gives the sender no action to take: the line is already typed, and an error would make the caller retry and type it twice.

Change: none.

## Outside my scope

- None found in the code I read. `crates/horch-e2e/tests/brief.rs:64-68` must change together with any fix for #379.
