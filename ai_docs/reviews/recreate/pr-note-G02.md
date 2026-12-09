## What changes

- The tokenizer reads JavaScript regex context from significant tokens and member names. An interpolated template is not a module path. `from` counts only at the end of an `import` or `export` clause, and `require` accepts a line break before `(`.
- A Python string continued by backslash-newline hides its body. `from . import x` gives a reference. Shell `<<<` is 1 operator, and a Ruby `<<~` or `<<-` heredoc accepts a lowercase delimiter.
- The lexer has a work budget per character. Each rule attempt charges its cost, and nested comments use 1 linear scan. The Rust, dotted-name and line-skip readers charge the parse budget. A file over the budget is unread, and the rest of the graph still resolves.
- A Python import depends on each package initializer on its module path, except the package that holds the importer.
- `graph` reads source files through folders opened 1 at a time below the task folder, with no symbolic link. It takes the transition lock and refuses a closed capability list inside that lock.
- `compare` matches outside and inside rows by `clean_id`. `--map` overrides 1 outside id. A row without `clean_id` gives exit 2. When 0 rows match by `clean_id`, stderr says that `--map` gives the pairs. Escaped quotes stay inside a literal, ids must match whole, inputs must be regular files, and the duplicate check is linear.
- The id and digest patterns of `capability-compare.schema.json` and `import-graph.schema.json` refuse a final newline.
- `gate1.py` and `cmd_gate1.py` read `app_triage` names at call time. This removes an import cycle, and a test imports each `intakelib.recreate` module alone.
- 2 flaky tests are exact: the clean-id check in `test_capability_discovery.py` and the closed-page check in `test_cdp_client.py`.

## Why

The second review found that the default comparison listed shipped capabilities as new work, and that common syntax added or dropped graph edges. It also found unbounded parse work and graph reads through a linked folder.

## Gotchas

- 2 outside revisions from 2 state bases with different secrets do not match by `clean_id`. Copy the secret, or pass `--map`.
- The other recreate schemas still use `^...$` id patterns, which accept a final newline under `re.search`.
