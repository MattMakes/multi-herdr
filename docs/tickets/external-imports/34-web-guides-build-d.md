# 34: Write the web platform guides, part D (perf-security)

<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `codex-sol` · **Parallel:** yes
**Kind:** feature
**Review:** none
**Check:** `cargo test -p horch-core --test skills_catalog`
**Own:** `skills/web-platform-guides/references/performance.md`, `skills/web-platform-guides/references/security.md`, `skills/web-platform-guides/references/js.md`, `skills/web-platform-guides/references/built-in-ai.md`, `skills/web-platform-guides/references/webmcp.md`, `skills/web-platform-guides/references/pwa.md`, `skills/web-platform-guides/references/privacy.md`, `skills/web-platform-guides/references/wasm.md`

## Goal

The category files `performance.md`, `security.md`, `js.md`, `built-in-ai.md`, `webmcp.md`, `pwa.md`, `privacy.md`, `wasm.md` exist in `skills/web-platform-guides/references/`. Each holds 1 guide for each entry of its spec file.

## Context

- You are a CLEAN worker. Do not open the repository `GoogleChrome/modern-web-guidance`, its website or its npm package. Your only inputs are the spec files `/Users/matthewscott/repo/v1/multi-herdr/ai_docs/plans/external-imports/web-guides-spec/<category>.md` for your categories (written by ticket 29) and this repository.
- The skill `skills/web-platform-guides/SKILL.md` exists (ticket 30). Read it first. 3 other workers write the other category files at the same time; do not touch them or `index.md`.
- A web worker reads 1 guide at a time, found by `rg`. So each guide must stand alone.

## Steps

1. For each spec entry write 1 guide in the category file, in this form:
   - Heading `## <id>` (the id of the spec entry, exactly, so that `rg "^## <id>"` finds it).
   - `Use when:` 1 sentence.
   - `Rules:` numbered, imperative, each with its reason in a few words.
   - `Example:` 1 minimum code example that you write yourself from "Platform features" and "Code shape". It must be valid HTML, CSS or JS. Use the standard names exactly as the spec states them.
   - `Fallback:` with the feature test.
   - `Support:` the status and date of the spec.
   - `See also:` ids.
2. Do not leave an entry out. If a spec entry is not clear enough to write a correct example, write the guide without the example and list the id in the DONE summary. Do not guess an API name.
3. Check each example for syntax: balanced braces and tags, real property names from the spec. For JS, run `node --check` on the example if `node` is installed.
4. Check: the count of `## ` headings in each file is equal to the count of entries in its spec file.
5. Run the Check line.

## Constraints

- The text is your own. Do not put a name of the source project or its owner, an `npx` command or a link to the source into a file.
- Do not contradict the Precedence paragraph of `skills/ui-taste/SKILL.md`.
- No length limit for a file. A guide is 15 to 45 lines.
- If the catalog test fails because the skill folder is over the size budget, add `web-platform-guides` to the budget-exempt list in `crates/horch-core/tests/skills_catalog.rs` with the reason "211 platform guides, read 1 at a time".
- Never read, print or use `ANTHROPIC_API_KEY`. No attribution lines in commits.
- Write no code comments (ADR 0004, `scripts/comments/comment_lint.py`).
- If a rebase at the land step has a conflict in an oracle or golden file, take the version of the base, then write the oracles again with `HORCH_BLESS=1` and read the diff.

## Done when

- The Check passes.
- The DONE summary gives the count of guides for each file and each id without an example.

## Report

Run `horch ledger finish`, then `horch ledger done`.
