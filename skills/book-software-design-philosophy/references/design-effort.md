# Design effort and scope

## Tactical and strategic work

- **Tactical (quick-fix) work** aims only at making the current task work.
  Each shortcut adds a small amount of complexity, and the amounts add up.
- **Strategic (investment) work** spends some extra time on structure now,
  so the next change is cheaper.

Recommend the strategic habit by default. Quick work is acceptable when:

- The code really will be thrown away.
- The team is exploring a domain nobody understands yet.
- A hard deadline is fixed and a design pass is already planned for after it.

In every one of these cases, record the debt in a ticket or a line in the
plan, so it is not lost. Never record it as a comment in the code.

## Scope discipline during edit work

When you are doing an edit task and see a design improvement the request did
not ask for:

1. Make only the requested edit.
2. Do not refactor nearby code, merge classes or add structure.
3. After the edit, list the improvement as an optional follow-up with its
   reason.

Example: a request asks you to repair a paging helper that is off by one,
and the module around it has two thin classes. Fix the boundary error only.
Then add: "Optional follow-up: `PageCursor` and `PageWindow` are shallow and
could merge into one `Pager`. Not changed in this fix."
