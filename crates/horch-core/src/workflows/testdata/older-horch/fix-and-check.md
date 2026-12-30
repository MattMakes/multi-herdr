# Map: fix-and-check

Spec: `horch workflow show fix-and-check --yaml`
Answers: slug=fix-and-check

| # | Title | Blocked by | Wave | Gate |
|---|---|---|---|---|
| 01 | [debug by backend-developer](01-debug-by-backend-developer.md) |  | 1 |  |
| 02 | [tdd by backend-developer](02-tdd-by-backend-developer.md) | 01 | 2 |  |
| 03 | [tdd by opus](03-tdd-by-opus.md) | 01 | 2 |  |
| 04 | [check by opus](04-check-by-opus.md) | 02, 03 | 3 |  |

## Waves

- Wave 1: 01
- Wave 2: 02, 03
- Wave 3: 04

## Critical path

01 -> 02 -> 04

## Open questions

None.
<!-- horch-plan: 4af3b88b798f897d4f870d035bd36df9afe42aab2e002d26411a06dbe80faed4 -->

# 01: debug by backend-developer

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `codex-sol` · **Parallel:** yes
**Kind:** report
**Category:** general
**Review:** none
**Check:** `test -s ai_docs/plans/fix-and-check/find-debug.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null || if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/plans/fix-and-check/find-debug.md" && cargo test`
**Skills:** `debug`
**Phase:** `fix-and-check/01`

Spec: `horch workflow show fix-and-check --yaml` (phase 01).

## Goal

Use the skill `debug` for the request of the operator. This is 1 step of the workflow "Fix and check". Follow these instructions of the operator for the step:

> Give the smallest input that fails.
>
> **Check:** `true`

## Steps

1. Read `request.md` (the request of the operator, word for word).
2. Follow this rule: Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.
3. Write `ai_docs/plans/fix-and-check/find-debug.md`.
4. Run the Check.

## Done when

`ai_docs/plans/fix-and-check/find-debug.md` reports the complete work of this step, and `cargo test` passes.
<!-- horch-plan: 93d15499aeadd279eab211af197a2a5868bdd18ba59080e4d91799c63ca6c40b -->

# 02: tdd by backend-developer

<!-- horch-ticket: 1 -->
**Persona:** primary `backend-developer`, fallback `codex-sol` · **Parallel:** yes
**Kind:** report
**Category:** general
**Review:** none
**Check:** `test -s ai_docs/plans/fix-and-check/left-tdd.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null || if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/plans/fix-and-check/left-tdd.md" && cargo test`
**Skills:** `tdd`, `debug`
**Phase:** `fix-and-check/02`

Spec: `horch workflow show fix-and-check --yaml` (phase 02).

## Goal

Use the skills `tdd`, `debug` for the request of the operator. This is 1 step of the workflow "Fix and check".

## Steps

1. Read `request.md` (the request of the operator, word for word), `ai_docs/plans/fix-and-check/find-debug.md`.
2. Follow this rule: Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.
3. Write `ai_docs/plans/fix-and-check/left-tdd.md`.
4. Run the Check.

## Done when

`ai_docs/plans/fix-and-check/left-tdd.md` reports the complete work of this step, and `cargo test` passes.
<!-- horch-plan: 06180719776756b35cb647b441fb9fbf404b7ef0f9af593eb30620d5012d38ba -->

# 03: tdd by opus

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** yes
**Kind:** report
**Category:** general
**Review:** none
**Check:** `test -s ai_docs/plans/fix-and-check/right-tdd.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null || if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/plans/fix-and-check/right-tdd.md" && cargo test`
**Skills:** `tdd`
**Phase:** `fix-and-check/03`

Spec: `horch workflow show fix-and-check --yaml` (phase 03).

## Goal

Use the skill `tdd` for the request of the operator. This is 1 step of the workflow "Fix and check".

## Steps

1. Read `request.md` (the request of the operator, word for word), `ai_docs/plans/fix-and-check/find-debug.md`.
2. Follow this rule: Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.
3. Write `ai_docs/plans/fix-and-check/right-tdd.md`.
4. Run the Check.

## Done when

`ai_docs/plans/fix-and-check/right-tdd.md` reports the complete work of this step, and `cargo test` passes.
<!-- horch-plan: 7736a53837133cc66b3126dee9fdc1082960362fc7e9293575f8f80c93368c63 -->

# 04: check by opus

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** yes
**Kind:** report
**Category:** general
**Review:** none
**Check:** `test -s ai_docs/plans/fix-and-check/end-check.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null || if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/plans/fix-and-check/end-check.md" && cargo test`
**Skills:** `check`
**Phase:** `fix-and-check/04`

Spec: `horch workflow show fix-and-check --yaml` (phase 04).

## Goal

Use the skill `check` for the request of the operator. This is 1 step of the workflow "Fix and check".

## Steps

1. Read `request.md` (the request of the operator, word for word), `ai_docs/plans/fix-and-check/left-tdd.md`, `ai_docs/plans/fix-and-check/right-tdd.md`.
2. Follow this rule: Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.
3. Write `ai_docs/plans/fix-and-check/end-check.md`.
4. Run the Check.

## Done when

`ai_docs/plans/fix-and-check/end-check.md` reports the complete work of this step, and `cargo test` passes.
<!-- horch-plan: e59656667982b491941480ec78a40967fd3751c7c96b83bfa65d0478ff651abd -->
