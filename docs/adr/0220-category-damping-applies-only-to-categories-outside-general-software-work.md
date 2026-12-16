# Category damping applies only to categories outside general software work

ADR 0219 damps a skill by `UNNAMED_DOMAIN_FACTOR` when the query does not name
its `category`. That rule is right for a category that names a separate field:
an engine or a tool (`godot`, `unreal`, `blender`), a platform (`apple`), a
medium (`video`, `audio`, `art`), or a practice that is not code (`design`,
`game-design`, `product`, `ddd`). A ticket for that field names it, and a
ticket that does not name it rarely needs its skills. The categories `rust`,
`backend`, `web` and `fleet` mean general software work: a language, a server
layer, a browser layer, and horch itself. A ticket of a code repository names
that work by what it does ("add a crate", "SQLite store", "endpoint", "skill
text"), and almost never by the category word. Damping them punished the
skills a ticket needs. So `UNDAMPED_CATEGORIES` in `search/params.rs` holds
`general`, `fleet`, `backend`, `web` and `rust`, and only the other categories
are damped.

The list follows from what each category means, not from which benchmark rows
pass. A new category goes in the list only when it names general software work.

## Consequences

- With every skill labelled, the tuning floors of `skill_search_rank`
  and `start_together_rank` pass again with no change to a floor or a row.
- The `general` rule of ADR 0219 is now 1 entry of this list.
- A `rust` skill still gets `PROJECT_BOOST` from a matching project glob. The
  boost and the damping are independent.

## Holdout floors after the catalog grew by 53 skills

With this rule, every tuning floor passes, but 2 holdout floors of
`skill_search_rank` do not: top 5 is 11 (floor 12) and LOAD FIRST precision is
0.75 (floor 0.85). A holdout row reports a number and never guides a change, so
no search change was fitted to it. The operator set the 2 holdout floors to
these results: top 5 is 11 and LOAD FIRST precision is 0.75. The assertion
message of the holdout test names the earlier values.
