# 30: New skill web-platform-guides: SKILL.md, catalog entries and persona mapping

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet-feature`, fallback `codex-terra` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `./scripts/phase-gate.sh && python3 -I skills/design-system/scripts/test_palette.py`
**Own:** `skills/web-platform-guides/SKILL.md`, `skills/README.md`, `teammates/frontend-developer.md`, `teammates/landing-page-builder.md`, `teammates/motion-engineer.md`, `teammates/design-critic.md`

## Goal

The fleet has a new skill `web-platform-guides` with a complete `SKILL.md`, it is in the skill catalog, and 4 personas have it. The guide files come in later tickets (31 to 35).

## Context

- You are a CLEAN worker. Do not open the repository `GoogleChrome/modern-web-guidance`, its website or its npm package, and do not read `ai_docs/plans/external-imports/web-guides-spec/`.
- The skill gives a web worker short guides on native HTML, CSS and browser APIs: 17 category files in `skills/web-platform-guides/references/` and an index `skills/web-platform-guides/references/index.md` with 1 line for each guide (`id`, `Use when`, file). Tickets 31 to 34 write the category files; ticket 35 writes the index.
- Category file names: `ui-behaviors.md`, `ui-components.md`, `ui-atoms.md`, `forms.md`, `css.md`, `visual-design.md`, `html.md`, `accessibility.md`, `user-experience.md`, `performance.md`, `security.md`, `js.md`, `built-in-ai.md`, `webmcp.md`, `pwa.md`, `privacy.md`, `wasm.md`.
- Decisions: no CLI and no network at run time; the worker finds a guide through the index and `rg` on `references/`. Precedence: the guides win on platform API use and browser support; `ui-taste` and the direction contract win on look; for a scroll effect a CSS scroll timeline is the first choice and GSAP is for what CSS cannot do (the Precedence paragraph is in `skills/ui-taste/SKILL.md`). Support data has the date 2026-11: the skill tells the worker to verify support for a feature that the guide marks as not widely available.
- The names of the source project and its owner do not go into a skill, a teammate file or the changelog.
- Mapping (decided): add the skill to the skill list of `frontend-developer`, `landing-page-builder`, `motion-engineer` and `design-critic`, in the field each file already uses (`skills:` or `available_skills:`).
- Look at a new skill of this run for the form: `skills/design-system/SKILL.md`. The catalog rules are in `crates/horch-core/tests/skills_catalog.rs`: `SKILL.md` at most 12288 bytes, folder at most 163840 bytes unless it is in the budget-exempt list, README tables sorted with 1 row for each skill. A lone backtick word that is a skill name (for example `check`) counts as a use of that skill.

## Steps

1. Write `skills/web-platform-guides/SKILL.md`: frontmatter in the form of the other skills, when to use, how to find a guide (index, then `rg`), how to apply a guide (rules, fallback, support check), precedence, and what the skill does not cover (browser extensions).
2. Add a 1-line placeholder `skills/web-platform-guides/references/index.md` that says the index comes with ticket 35, so that the folder exists.
3. Add the skill to `skills/README.md` and to the 4 teammate files.
4. The folder will be larger than 163840 bytes after tickets 31 to 34. Add `web-platform-guides` to the budget-exempt list now only if the test `skills_budget_exempt_only_over_budget` permits an entry that is under budget; if it does not, leave it out and state that in the DONE summary for ticket 35.
5. Run the Check line. If only oracle or golden tests fail because of the new skill, bless them with `HORCH_BLESS=1` and read the diff.

## Constraints

- `skills/copied.json` gets no entry: the skill holds no copied file.
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- `horch teammates --json` shows the skill for the 4 personas (run it with the binary of your worktree: `cargo run -q --bin horch -- teammates --json`).

## Report

Run `horch ledger finish`, then `horch ledger done`.
