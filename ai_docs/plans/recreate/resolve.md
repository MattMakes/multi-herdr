**Check:** none

# Resolve the open questions of the spec recreate

## GOAL

The spec `docs/specs/recreate.md` has no open question. Each of its 7 open questions is a decision in the body of the spec.

## CONTEXT

The operator told the orchestrator to use the recommendation for each open decision. The orchestrator accepts option (A) for each of the 7 questions.

1. Test seams: (A). 2 existing seams and 1 new loopback seam for the Chrome client.
2. Names: (A). Skill `app-recreate`, teammate `app-recreator`, observer `intake-observer`.
3. Shared library: (A). `intakelib` stays in `skill-intake`. The teammates carry both skills.
4. Limits of the copied-text check: (A). They stay configurable.
5. Nested sandbox on macOS: (A). The observer runs the sandboxed runner. The first implementation ticket verifies this. The fallback is a run by the controller.
6. Destination writes: (A). The tool writes directly when the path is writable. If not, it prints the export command for the operator.
7. Test folder: (A). `tests/skills/app-recreate/`.

## STEPS

1. Read `docs/specs/recreate.md` on your branch.
2. Move each accepted option into the section of the spec that it changes. Write it as a decision, not as an option.
3. Remove the rejected options.
4. Replace the content of "Open Questions" with the line `None.`
5. Read the spec again. Correct each line that contradicts a decision.

## CONSTRAINTS

- Change only `docs/specs/recreate.md`.
- Do not read `/Users/mascott/projects/rea`, `ai_docs/research/rea/deep/` or `ai_docs/research/rea/digest/`.
- Do not drop your worktree before the finish step.

## DONE WHEN

- `grep -c "Recommendation" docs/specs/recreate.md` prints 0.
- The section "Open Questions" holds only `None.`

## REPORT

Send the summary with `horch ledger done`.
