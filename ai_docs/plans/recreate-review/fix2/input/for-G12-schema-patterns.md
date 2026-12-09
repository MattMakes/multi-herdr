# For G12: final newline in schema patterns (V02-F11)

- The validator `skills/skill-intake/scripts/intakelib/schema.py` uses `re.search`, so a pattern that ends with `$` accepts a value with 1 final newline.
- A central correction in `schema.py` failed the complexity check (the function `_check` was already above the limits), so it was reverted. Do not edit `schema.py`.
- G02 changed its 2 schemas (`capability-compare.schema.json`, `import-graph.schema.json`): each pattern ends with `$(?!\n)`.
- Your part, when all other tasks are landed: make the same change in each other schema of `skills/app-recreate/schemas/` that has a pattern which ends with `$` (17 files on the run branch at the time of this note).
- Add 1 test that loads each schema of that folder, finds each `pattern` that ends with `$` and not with `$(?!\n)`, and fails if 1 exists. Add 1 test that a clean ID with a final newline is refused by the unit-report schema.
