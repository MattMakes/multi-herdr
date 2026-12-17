# Skills and teammates use a closed 16-value category axis

A category names the field of a piece of work: an engine, a platform, a
medium, a practice or general software work. The axis is the closed enum
`Category` in `crates/horch-core/src/skill_graph/schema.rs`, with 16 values:
`godot`, `unreal`, `blender`, `apple`, `video`, `ddd`, `rust`, `backend`,
`web`, `design`, `art`, `game-design`, `audio`, `product`, `fleet` and
`general`. Every bundled skill sets `category:` in `graph/logic.yaml`. A
skill that is not bundled can omit it, because `schema_version` stays 1 and a
graph from an older horch has no category: it reads as `general`, and
`horch skills graph check` prints 1 warning that names the skill. Every teammate
that is not generic sets 1 or 2 `categories:`, and a generic teammate sets
none. A ticket can set `**Category:**` after `**Kind:**`, and the task ledger
stores it in `tasks.category` (schema version 13). The work kind stays in
`phase` and `**Kind:**`. A category never says whether the work is research,
a plan, a build or a review.

## Consequences

- An unknown word fails `horch skills graph check`, `horch teammates
  --check`, the ticket check of `add-map` and the `CHECK` of the column.
- Each category except `general` needs at least 1 offered teammate that is
  not generic.
- A ticket with no `**Category:**` gets a derived one: the majority category
  of its `**Skills:**`, else the category of the first skill, else
  `general`. A derived category is advisory. `add-map` prints a warning and a
  notice for a persona outside the category, and it never refuses a ticket
  for it.
- A new value is a change to the enum, its tests and this record.
