# From H02 (compare) for H12: 2 text changes

1. W02-F11, `skills/app-recreate/references/export-and-compare.md` near line 126: add the rule "an unknown in either row gives `unknown_coverage`, also when the normalized rules differ". `test_compare.py` line 193 shows this behavior.
2. W02-F2: `recreate compare` now prints a line to stderr when it pairs rows by `clean_id` across 2 lists with different `task_id` values. The line tells the operator to use `--map FILE` when the lists come from 2 apps. Say this in the comparison section of the skill text.
