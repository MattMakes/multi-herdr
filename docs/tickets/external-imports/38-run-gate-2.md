# 38: Whole-run gate on fleet/external-imports after the 3 builds

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `codex-terra` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none

## Goal

Run the whole-run gate on the tip of `fleet/external-imports` and report the result.

## Steps

1. Run `horch ledger run gate --run external-imports`. The run check is `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py` plus `python3 -I skills/web-platform-guides/scripts/test_check_index.py`; if the recorded run check does not include the last command, run it by hand after the gate and report its result.
2. If the gate fails, do not fix. Report the failing tests with the log path.
3. Run `gh pr checks 467` and report it.

## Constraints

- Change no file. Never read, print or use `ANTHROPIC_API_KEY`.

## Done when

The DONE summary gives the tip commit, the gate result, the log path, each skipped step and the result of `gh pr checks 467`.

## Report

Run `horch ledger done`.
