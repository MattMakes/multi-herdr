---
name: book-pragmatic-programmer
description: Use when someone wants a design, codebase or plan scored on craft principles, wants to know if 2 similar code blocks are duplication, wants to begin uncertain work, wants to place assertions or preconditions, wants to halt codebase decay, wants a database, framework or vendor choice to stay reversible, wants a range or three-point estimate, or wants to keep their skills current. Judges the work against 7 principles - 1 home for each piece of knowledge, independent parts, thin slices or throwaway experiments, contracts that fail early, early decay repair, decisions you can undo, and range estimates with steady learning. Do not use for generic quality or advice requests.
---

# Software craft principles

`code-standard` and the project's own rules win when this book says something
else.

In this skill, the user is whoever gave the task. A worker in a fleet sends
each question or approval request to the orchestrator as a message, and does
not wait for a person in the chat.

This skill gives advice only. It runs no program, opens no network connection and edits no file on its own. All numbers in it are computed in the answer text.

## Choose the mode

Read the request and pick 1 mode:

| Request | Mode | Reference |
| --- | --- | --- |
| Rate a system, codebase or design | Full diagnostic | `references/diagnostic.md` |
| 2 look-alike code blocks, or a duplication question | Duplication | `references/duplication-and-coupling.md` |
| How tangled a design is | Coupling | `references/duplication-and-coupling.md` |
| How to begin under uncertainty, or a slice missed its goal | Slices and experiments | `references/slices-and-experiments.md` |
| Preconditions, invariants, assert or handle | Contracts | `references/contracts.md` |
| Rot, workarounds, skipped tests, team-level decay | Decay | `references/decay.md` |
| Vendor, database, framework or configuration choice | Reversibility | `references/reversibility.md` |
| A time estimate, three-point values, or a log of past estimates | Estimation | `references/estimation.md` |
| Keeping technical knowledge current | Learning | `references/learning.md` |

If the question concerns a single principle, answer in that mode and skip the full score.

## Full diagnostic

1. Answer each of the 7 questions in `references/diagnostic.md` with yes, no or unknown.
2. Count an unknown as no. For each unknown, say which fact would change the answer.
3. Multiply the yes count by 10, divide by 7, and round to an integer. Use the table in the reference.
4. State the band of the score.
5. List every question that did not get yes, each with its 1 fix.

Never give a score without the list of failed questions and their fixes.

## Rules that apply in every mode

- Invalid data is never patched over. Do not suggest a silent fallback or an invented default value.
- Stay inside the scope the user asked for. When you see a defect outside it, describe the defect and suggest a repair. Change it only when the user approves, or when the repair falls inside the requested work. Never refactor uninvited, never bundle a refactor into every change, and never keep a task open to wait for an unrelated repair.
- A delivery plan stops at a non-production environment. Shipping to production requires a clear go-ahead from the project owner or the operator. When the requester tells the agent to put a slice live, get that go-ahead first and do not ship without it. The same holds for any experiment in production.
- Estimates are ranges, never 1 bare number. When the requester wants one figure, still give the range and explain that 1 figure claims a precision the work does not have. Label a three-point range as heuristic. State a numeric confidence only from the observed coverage of past ranges.
- In a three-point estimate, each value must be a finite duration of 0 or more, with optimistic <= most likely <= pessimistic. Otherwise it is an input error. Ask for corrected inputs and compute nothing.

## Answer shape

- Diagnostic: score, band, failed questions, 1 fix for each.
- Single principle: the decision, the reason, and the next concrete step.
- Estimate: the arithmetic shown step by step, then the range and the worst case.

## What this skill touches

- Hosts: none. The skill makes no network call.
- Reads: none. It works from what the user tells it.
- Writes: none. Advice is returned in the reply.
- Programs: none. It runs no command or tool.
