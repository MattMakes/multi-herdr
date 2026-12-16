# Output shapes

Keep labels, order and table columns exactly as shown. A later tool or a
person compares reports, so the shape does not drift.

## Audit report

```markdown
## Audit: PATH_OR_TITLE_OF_THE_PAGE

**Score:** S/10 (BAND_NAME) · **Shippable:** yes | no
**Diagnostic:** N/10 checks passed. Failed:
- #CHECK_NUMBER CHECK_NAME: one-line reason
**Doc type / reader:** TYPE / READER and skill level
**Language:** LANGUAGE. Skipped [EN] rules: none | RULE_IDS
**Local style guide:** FILE_OR_HABIT that was honored | none found
**Blocking:** count, with IDs | none

### Findings

| # | Location | Rule | Before | After | Severity |
|---|----------|------|--------|-------|----------|
| 1 | HEADING > SUBHEADING (line N) | ID Short name | old text | new text | LEVEL |

**Rewrite plan:** the plan from the score band, plus the A and N items.
```

Field notes:

- Location: the chain of headings down to the finding. For a file, add the
  line number.
- Rule: exactly 1 ID and its short name from `rule-catalog.md`. Two IDs only
  when one edit fixes both, and then the row takes the higher severity.
- Severity: copy it from the catalog.
- Language: on a page that is not in English, list every `[EN]` rule that was
  skipped.

## Improve output

```markdown
Score X/10 -> Y/10 · Shippable: yes | no · Blocking: count, with IDs | none

(the complete revised document, not a diff)

## Change log

| Change | Rule | Why |
|--------|------|-----|
| what changed | ID Short name | reason in one line |
```

One row per edit. Facts stay as they were. A fact that has no source keeps
`TODO(verify): WHAT_TO_CONFIRM` beside it.

## Write output

The new page in the skeleton of its type (`doc-types.md`). Each fact without
backing from source, help text, tests or the user carries
`TODO(verify): WHAT_TO_CONFIRM` in line. After the page, add 1 line:

```markdown
**Shippable:** yes | no · **Blocking:** count, with IDs | none
```

## Worked example: audit of an invented README

Input page (fictional, harmless):

```markdown
# Getting Started With Stashbox

We are super excited about our new cloud sync, coming soon!

## Installing

stashget add <your-package-name>

Run `stashbox backup --turbo` for faster backups. Docs: [click here](docs/).
```

The tool's argument parser defines `backup` and `--dest`. It has no `--turbo`.

```markdown
## Audit: README.md

**Score:** 3/10 (Rewrite) · **Shippable:** no
**Diagnostic:** 3/10 checks passed. Failed:
- #1 Reader and outcome: the opening names no reader and no outcome
- #3 Facts: `--turbo` is not in the parser
- #4 Headings: title case and an -ing heading
- #6 Samples: no lead-in, unexplained placeholder
- #7 Voice: first person
- #8 Accessible links: "click here"
- #9 Time-bound words: "new", "coming soon"
**Doc type / reader:** README / first-time visitor, unknown skill level
**Language:** English. Skipped [EN] rules: none
**Local style guide:** none found
**Blocking:** 1 (R5)

### Findings

| # | Location | Rule | Before | After | Severity |
|---|----------|------|--------|-------|----------|
| 1 | Getting Started With Stashbox > Installing (line 9) | R5 Verified facts | `--turbo` for faster backups | `--turbo` TODO(verify): false, the parser defines no such flag | Blocking |
| 2 | Getting Started With Stashbox (line 3) | V9 No future features, V1 Second person | We are super excited about our new cloud sync, coming soon! | Stashbox copies folders to a backup location. | High |
| 3 | Getting Started With Stashbox (line 1) | S1 Sentence case | Getting Started With Stashbox | Get started with Stashbox | Medium |
| 4 | Getting Started With Stashbox > Installing (line 5) | S2 Heading form | Installing | Install Stashbox | Medium |
| 5 | Getting Started With Stashbox > Installing (line 9) | S9 Link text | click here | Stashbox documentation | Medium |
| 6 | Getting Started With Stashbox > Installing (line 7) | P8 Sample framing | bare install line | "To install Stashbox, run the following command:" plus a language tag | Medium |
| 7 | Getting Started With Stashbox > Installing (line 7) | P11 Placeholders | `<your-package-name>` | `PACKAGE_NAME`, explained after the sample | Medium |

**Rewrite plan:** rewrite from the README skeleton. Confirm the speed flag
with the orchestrator before the page ships.
