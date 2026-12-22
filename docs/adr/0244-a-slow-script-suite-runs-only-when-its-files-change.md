# A slow script suite runs only when its files change

2 suites took 87 % of the CI `scripts` job on 2026-12-21: `app-recreate`
(560 s) and `skill-intake` (266 s). Most pull requests touch no file that
these suites read, so the result cannot change.

`scripts/script-tests.sh` starts the `skill-intake`, `app-recreate`, `godot`
and `ddd` suites through `step_if_changed`. It names the files that the suite
reads, and compares them with the base: `SCRIPT_TESTS_BASE` when it is set,
else the merge base with `main`. The hark step uses the same comparison. CI
sets `SCRIPT_TESTS_BASE=HEAD^1`, which is the tip of `main` in the merge
commit that a pull request run checks out.

The filter is in the runner and not in `paths:` of the workflow, so the gate
and CI decide the same way ([ADR 0198](0198-dead-code-the-compiler-cannot-see-fails-a-text-check.md)).

## Consequences

- **A suite that starts to read a new file needs that file in its list.** If
  not, a change to that file does not start the suite.
- **Every doubt runs the suite**: no base, a base that git cannot read, or a
  change to `scripts/script-tests.sh`. A manual run of the `ci` workflow
  sets no base, so it runs everything.
- **The Rust tests have no filter.** The binary embeds `skills/` and
  `teammates/`, and the tests read `docs/`, so nearly every change is an
  input.
