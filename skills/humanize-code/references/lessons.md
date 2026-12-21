# Lessons

After the report, turn what the run fixed into at most 5 general rules. A rule helps the next code be right the first time.

## Where a lesson goes

Write `$WORK/lessons.json` and the preview. Then stop. Merge into an `AGENTS.md` only when the operator or the ticket says so. Then use the `AGENTS.md` nearest to the target file, or the file that they name.

Why the merge is guarded: the research found that model-written context files lowered agent success and raised cost, and that short human-written ones helped (`references/sources.md`). A lesson that a check enforces is worth more than a line of text. Prefer a lint, a guard row or a `horch rules` check, and name it in `check`.

## Commands

`LL` is `python3 -I <skill folder>/lanes/lessons/lessons.py`.

```
LL check --lessons $WORK/lessons.json
LL render --lessons $WORK/lessons.json > $WORK/lessons-preview.md
LL merge --lessons $WORK/lessons.json --agents <path>/AGENTS.md [--max 12] [--include-seen-once]
```

- `check` prints 1 line for each problem, as `<id>: <rule>: <detail>`, and exits 1. When all is correct, it prints nothing and exits 0.
- `render` checks, then prints the section.
- `merge` checks, then takes each lesson whose `seen`, plus the `seen` of the same id already in the section, is 2 or more. It prints 1 line for each lesson it leaves out, as `<id>: seen-below-2: seen <n>; --include-seen-once takes it`. `--include-seen-once` takes every lesson; only the operator passes it. The limit of 2 is a design choice, not a research result. When it takes no lesson, it changes no byte. Then it writes the section between `<!-- humanize-code:lessons:start -->` and `<!-- humanize-code:lessons:end -->`. With no markers, it puts the section before `## Child KEYS Index`, or at the end. It changes no other byte. It exits 1 and writes nothing when the markers are broken or someone edited the section by hand.
- A usage error exits 2.

## lessons.json

```json
{"lessons": [{"id": "one-job-per-function", "rule": "Give each function 1 job.",
  "kind": "do", "why": "A reader holds 1 idea at a time.",
  "bad": "fn save_and_notify(order: &Order) { ... }", "good": "fn save(order: &Order) { ... }\nfn notify(order: &Order) { ... }",
  "language": "rust", "lanes": ["S"], "candidates": ["S-004"], "seen": 2, "check": "none"}]}
```

- `seen`: the count of candidates or runs that taught the lesson.
- `check`: the lint, guard row or `horch rules` check that enforces the lesson, for example `clippy::needless_bool` or `guard row: pass_through`, or `none`. `render` and the merged section show it as `Check: <check>`.

`lanes/lessons/example-lessons.json` holds 3 lessons that pass `check`.

## The rule store

`horch rules import-lessons` turns each lesson into a proposal in the rule store of horch. A proposal is a rule that waits for the operator. No teammate gets it before the operator approves it. After the approval, horch gives the rule to each teammate whose task is in the language of the rule.

```
horch rules pending
horch rules approve <id>
horch rules decline <id>
```

- `pending` lists the proposals. `approve` puts 1 proposal into the store. `decline` removes it.
- A declined text is not proposed again.

## Rules of check

- Every field is present with its type. `id` is kebab-case and unique.
- `rule` is 1 sentence of at most 20 words. It starts with a verb. A `do-not` rule starts with "Do not". It names no identifier: no backtick, `/`, `::`, `name(`, snake_case, CamelCase or file name.
- `why` is 1 sentence of at most 20 words.
- `bad` and `good` have 1 to 12 lines each, no code fence, and differ.
- `kind` is `do` or `do-not`. `candidates` names 1 or more candidate ids. No em dash.
- `check` is 1 line that is not empty: a check name or `none`.

## Merge behavior

- A section written before the `Check:` line existed fails with `section-format`. Remove it and merge again.
- A lesson whose `id` is already in the section adds its `seen` and keeps the older text.
- The same lesson merged again changes nothing.
- The section keeps the `--max` lessons with the highest `seen`, then by `id`.

## How to write a general lesson

- Name no file, function, type or module of the project. A new developer must be able to apply it to a file they never saw.
- State the habit, not the fix: "Give each function 1 job.", not "Split the save function".
- Keep `bad` and `good` short. They differ only in the point of the rule.
- Use generic names in the examples (`order`, `shape`, `save`), not the names of the target code.
- Prefer 1 lesson that covers many candidates to 1 lesson for each candidate.
- Do not write a lesson that restates a rule of `code-standard`. Cite the candidate ids that taught it.
