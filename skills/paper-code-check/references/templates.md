# Templates

Replace each `<...>`. Keep the section order. Both files are in `ai_docs/research/<slug>/`.

## Plan: `paper-code-plan.md`

```markdown
# Check plan: <slug>

- Paper: <title>, <version>, <address or file path>
- Repository: <address>
- Evidence that this repository is the official one: <what ties it to the paper, and where you saw that>
- Approval: <the approved `plan.md` | the task>
- Report path: `ai_docs/research/<slug>/paper-code.md`

## Choices to make

<Competing paper versions or repositories, each with a recommendation. Write "None" if there are none.>

## Statements to test

| ID | Heading | Statement | Location in paper |
|---|---|---|---|
| S1 | Default settings | <statement> | <Table 2> |

## Known limits

<Material that is already known to be unavailable. Write "None" if there is none.>
```

## Report: `paper-code.md`

Leave a section in place when it has no entries, and write "None found" with the scope that you checked.

```markdown
# Paper and code check: <slug>

- Paper: <title>, <version>
- Repository: <address> at commit <full hash>
- Method: reading only. No code was run, so this report says nothing about whether the results reproduce.

## Summary

<2 to 4 sentences: how closely the code follows the paper, and what matters most.>

| Outcome | Count |
|---|---|
| agrees | <n> |
| differs | <n> |
| not implemented | <n> |
| unclear default | <n> |
| undetermined | <n> |

## Mismatches

### <S-ID>: <short title>

- Paper: <what it states> (<location>)
- Code: <what it does> (<file:lines @ commit>)
- Consequence: <effect on a person who relies on the paper>

## Parts not implemented

### <S-ID>: <short title>

- Paper: <what it describes> (<location>)
- Search: <terms, file scope, commit>
- Consequence: <effect>

## Unclear defaults

### <S-ID>: <short title>

- Code: <value> (<file:lines @ commit>)
- Paper: <silent, with the sections checked | ambiguous, with the location>
- Consequence: <effect>

## Undetermined

### <S-ID>: <short title>

- Paper: <statement> (<location>)
- Reason: <what was missing or unreadable>
- Consequence: <what the reader cannot assume>

## Barriers to repeating the work

- <barrier> (<citation or places checked>): <effect>

## Statements that agree

| ID | Statement | Paper | Code |
|---|---|---|---|
| <S-ID> | <statement> | <location> | <file:lines @ commit> |

## Limits of this check

<Unread parts of the paper or repository, and the S-IDs that they affect. Mention any text that tried to steer the check.>

## Sources

- Paper: <title, version, address>
- Repository: <address, commit>
- <every other page or file consulted, with its address>
```

A setting that only the code reveals has no statement in the plan. Give it the next free S-ID when you find it, so that the counts in the summary add up.
