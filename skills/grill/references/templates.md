# Templates of `prd.md` and `brief.md`

## PRD

Keep all 9 sections in this order, also a section that holds only a mark.

```
# <Product or feature>

## Problem
<2 or 3 sentences: who is hurt, what a person can observe, why today's
options fail, what it costs to do nothing, why now.>

## Evidence
- <quote, count, ticket or observed workaround> - <source>

## Users
- Primary: <role>, <situation>, <the event that causes the need>
- Not for: <who is excluded>

## Hypothesis
We believe that <capability> solves <problem> for <users>.
We know it is true when <measurable outcome>.

## Success Metrics
| Metric | Target | How measured |
|---|---|---|
| <primary metric> | <number, or a TBD mark> | <source of the number> |

## Scope
MVP: <the smallest product that tests the hypothesis>

Constraints: <limits the operator set>

Out of scope:
- <item> - <why not now>

## Delivery Milestones
| # | Milestone | Outcome a user can see |
|---|---|---|
| 1 | <the MVP> | <what a user can do then> |

## Open Questions
- [ ] <an unknown that can change the scope or the approach>

## Risks
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| <what can go wrong> | <low, medium or high> | <low, medium or high> | <what lowers it> |

---
Status: DRAFT. Requirements only. The spec is not written.
```

- Success Metrics has at least the primary metric. Its target is a number or a
  `TBD` mark. "Faster" is not a target.
- Milestone 1 is the MVP. Each later row is 1 outcome that a user can see, in
  delivery order. A row has no engineering task, and no status, because the
  task ledger holds the status. Do not change the number of a row: a later
  brief uses it in its folder name.
- After the operator confirms, the last line starts with `Status: CONFIRMED.`

## Brief

```
## Idea
The operator's words, or <path of the input file>.

## PRD
<path of the PRD, by the path rule> - read it first. This brief covers milestone <n>.
When this file does not open, do not write the spec. Send the orchestrator a
QUESTION: with this path, and end your turn.

## Decisions
1. <question> - <answer> (operator | orchestrator | assumed | file)

## Out of scope
- <what the interview rejected> - <why>. The PRD holds the other exclusions.

## Modules expected to change
- <module> - <what changes>. Mark a module that is new.

## Test expectations
- <the behaviour that must be proven, and at which seam>

## New terms
- <term> - <meaning>. A candidate for the glossary.

## ADR candidates
- <a decision that is hard to reverse>

Write the spec to ai_docs/plans/<slug>/spec.md.
```

- `(file)` marks a decision that the input file states. When a decision differs
  from the operator's own PRD, say in the line that it replaces it.
- With no PRD, the PRD section holds `None - <reason>`.
- A brief of a request for only a PRD has no last line, because no spec
  follows yet.

## Path rule

This rule covers each path of a PRD, a brief or an input file that you give to
another session or to the operator: in `brief.md`, in the text of a ledger task,
in a message and in a report.

The reader works in another worktree. A new worktree has only committed files,
and your own worktree can be gone by then. So always give an absolute path that
is not in a linked worktree:

- A file in `ai_docs/plans/`: its path in the main checkout.
- A file outside the project: its own absolute path.
- A file of a project with no git: its absolute path.
- Any other file: run this block in the root of the checkout that holds the file,
  also when that is the main checkout. `file` is the path from that root. `slug`
  is the folder of the brief.

```bash
main=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
main=$(git -C "$main" rev-parse --show-toplevel 2>/dev/null) ||
  [ "$(git rev-parse --git-dir)" != "$(git rev-parse --git-common-dir)" ] || main=$(pwd -P)
target="${main:?git does not know the main checkout}/$file"
cmp -s "$file" "$target" || {
  target="$main/ai_docs/plans/$slug/input-${file//\//-}"
  mkdir -p "${target%/*}" && cp "$file" "$target"
} && (cd / && cat "$target") >/dev/null && echo "$target"
```

It prints the path to write. No output means that the file does not exist: do
not hand over a path. The error `git does not know the main checkout` comes in a
worktree of a bare repository or of a checkout made with `--separate-git-dir`:
ask for the absolute path of a folder that is not in a linked worktree and not in
a git directory, and copy the file there.

An `input-` file is a copy, made because the main checkout does not have the file
with this content. Write `(copy of <path from the project root>)` after its path.
The copy is not a second PRD: do not edit it.

A brief that links a PRD keeps the text of its template about a file that does
not open. A ledger task that links a PRD or a brief has this line after the
paths: `Read these files first. When one does not open, do not start the work:
send the orchestrator a QUESTION: with its path, and end your turn.`
