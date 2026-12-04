# 36: Align the fleet web skills with the web platform guides

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `skills/ui-taste/`, `skills/motion-gsap/`, `skills/landing-page/`, `skills/ui-redesign/`, `skills/design-system/references/ux-guidelines.md`, `skills/design-system/references/components.md`, `skills/design-system/references/shadcn-tailwind.md`, `skills/design-system/references/styles.md`

## Goal

No fleet web skill contradicts a guide of `skills/web-platform-guides`, and each fleet web skill sends the worker to those guides for platform API use.

## Context

- You are a CLEAN worker. Do not open the repository `GoogleChrome/modern-web-guidance`, its website or its npm package. Your source of truth is `skills/web-platform-guides/` in this repository.
- Ticket 15 of this run already fixed 3 contradictions (native dialog, animation to intrinsic size, CSS scroll timelines before GSAP) and added the Precedence paragraph to `skills/ui-taste/SKILL.md`. Do not do that work again; verify it.
- Operator decision: the fleet rules follow the direction of the modern platform guidance. The guides win on platform API use and browser support. `ui-taste` and the direction contract win on look.

## Steps

1. Audit each `.md` file under Own against the guides. Write the result to `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/plans/external-imports/web-alignment-audit.md`: 1 row for each rule that a guide contradicts or makes obsolete, with file, line, the guide id and the new rule text. Also 1 row for each place where a fleet skill gives platform API advice that a guide covers better (for example popover, anchor positioning, view transitions, `:has()`, container queries, autofill, `:user-invalid`).
2. Apply each row. Rewrite the rule in place. Do not copy a guide into another skill: name the guide id and the file `skills/web-platform-guides/references/<category>.md`.
3. Add 1 line that points to the Precedence paragraph and to the skill `web-platform-guides` in `skills/motion-gsap/SKILL.md`, `skills/landing-page/SKILL.md` and `skills/ui-redesign/SKILL.md`, if the line is not there.
4. Run the Check line. Bless oracles if only they fail because of intended text, and read the diff.

## Constraints

- Do not edit `skills/design-system/SKILL.md`, `tokens.md`, `palettes.md`, `skills/web-platform-guides/` or a teammate file.
- Keep each `SKILL.md` at 12288 bytes or less.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- The audit file exists and each row is marked "applied".
- The DONE summary gives the count of rules changed for each skill.

## Report

Run `horch ledger finish`, then `horch ledger done`.
