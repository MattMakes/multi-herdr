# The project skill overlay

The persona of a worker names its skills. A project can add skills to, and
drop skills from, the skill bundle of each worker that `horch spawn` starts
in that project. The file is `.fleet/skills.toml` at the project root. The
file is optional.

## Format

- `add = ["<id>", ...]`: skills that go into the bundle. The briefing names
  each one in the list "Skills you are expected to use".
- `drop = ["<id>", ...]`: skills that go out of the bundle. A drop also
  removes a skill of the phase.
- `[role.<persona>]`: the same 2 keys for 1 persona, for example
  `[role.opus]`. The name is the persona name, not the worker name.

An id is a bundled skill or an installed skill (`horch skills`). An operator
skill and a plugin skill are not in the scope of this file. The file is a
small part of TOML: comments, the 2 lists of quoted ids, and role tables.
Write the project lists before the first role table.

## Order of the rules

1. The skills of the persona, its phase and its `skills_when` matches.
2. Plus the project `add`.
3. Minus the project `drop`.
4. Plus the role `add`.
5. Minus the role `drop`.
6. Plus the skills of the ticket (`**Skills:**`, see `ticket-format.md`).

In 1 table, `drop` wins over `add`. A role `add` puts back a skill that the
project dropped. A ticket skill wins over each `drop`.

## Errors

- An unknown id: `horch spawn` prints the error with the file path. The spawn
  continues without that id. `orchestrate` and `skill-creator` in `add` are
  errors too, because they belong to the orchestrator only.
- A file that does not parse, or an unknown key: `horch spawn` prints the
  error with the file path and the line. The spawn continues without the file.
- A persona that cannot load skills: `horch spawn` prints a note. The spawn
  continues without the file.

`horch skills doctor` prints the overlay of the current project and each
unknown id of each table. It exits 1 when it finds a problem.

## Example: a Godot project

```toml
add = ["godot-build-verify", "godot-visual-verification"]

[role.opus]
add = ["godot-debug-levers"]
drop = ["trace"]
```
