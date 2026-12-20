# Lessons lane: notes for the skill step "Teach"

## Commands

- `python3 -I lanes/lessons/lessons.py check --lessons lessons.json`: prints 1 line per problem as `<id>: <rule>: <detail>` and exits 1. Exit 0 prints nothing.
- `python3 -I lanes/lessons/lessons.py render --lessons lessons.json`: checks, then prints the section for a preview.
- `python3 -I lanes/lessons/lessons.py merge --lessons lessons.json --agents <path>/AGENTS.md [--max 12]`: checks, then writes the section between `<!-- humanize-code:lessons:start -->` and `<!-- humanize-code:lessons:end -->`. With no markers, it puts the section before `## Child KEYS Index`, or at the end. It changes no other byte.
- A usage error exits 2. `merge` exits 1 and writes nothing when the markers are broken or the section was edited by hand (`markers`, `section-format`).

## lessons.json

`{"lessons": [...]}`. Each lesson has: `id`, `rule`, `kind` (`do` or `do-not`), `why`, `bad`, `good`, `language` (the code fence language), `lanes` (`A`, `S`, `C`), `candidates` (ids such as `S-004`), `seen` (1 for a new run). `example-lessons.json` holds 3 lessons that pass.

## Rules of check

- `field-type`: every field is present with its type.
- `id-kebab-case`, `id-unique`.
- `rule-one-sentence`, `rule-max-words` (20), `rule-starts-with-verb`, `rule-names-no-identifier` (no backtick, `/`, `::`, `name(`, `snake_case`, `file.ext`, `CamelCase`), `rule-matches-kind` (a `do-not` rule starts with "Do not", a `do` rule does not).
- `why-one-sentence`, `why-max-words` (20).
- `example-lines` (1 to 12 lines each), `example-no-fence`, `examples-differ`.
- `kind-value`, `candidates-present`, `no-em-dash`.

## Merge behavior

- A lesson whose `id` is in the section adds its `seen` and keeps the older text.
- The section stores a fingerprint of each merged lesson. The same lesson merged again changes nothing.
- The section keeps the `--max` lessons with the highest `seen`, then by `id`. The others are dropped.

## How to write a general lesson

- Name no project file, function, type or module. A new developer applies it to a file they never saw.
- State the habit, not the fix: "Give each function 1 job that its name states.", not "Split the save function".
- Keep `bad` and `good` short. They differ only in the point of the rule.
- Use made-up generic names in the examples (`order`, `shape`, `save`), not the names of the target code.
- Write at most 5 lessons per run. Prefer 1 lesson that covers many candidates over 1 lesson per candidate.
