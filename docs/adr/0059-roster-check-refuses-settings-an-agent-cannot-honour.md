# Roster check refuses teammate settings an agent cannot honour

A teammate file must mean exactly what it launches. Where a setting has no
equivalent on a teammate's harness, `horch teammates --check` and the flag
mapping refuse it instead of approximating it, so no worker silently runs
with more permission or less restraint than its file states. A file that
claims a setting that is not happening is worse than an error. For the same
reason the teammate parser refuses unknown keys: a misspelled key would
otherwise be ignored, and the worker would launch without the permissions or
tools its author believed were set.

A Claude teammate can start with `--setting-sources ""`
(`setting_sources: []`), which loads none of the operator's user, project
or local settings. That is the lever for starting an agent clean, and it is
how a teammate sheds the operator's globally enabled plugins. What a clean
start drops by accident is checked, because "clean" can silently mean "more
than before".

## Consequences

- A permission mode with no analogue on a harness is an error, never a
  downgrade to something more permissive. OpenCode has only `--auto` and no
  read-only mode. Codex and `agy` have no manual or "don't ask" mode. A
  worker left to prompt in a pane nobody watches stalls for ever.
- `permission_mode: auto` does not keep an `agy` worker in its worktree. Its
  only bypass opens most of the home folder to terminal commands and lets the
  agent leave the sandbox.
- pi and Prime take no `permission_mode` at all. They run their tools
  without asking, so a mode there implies a restraint that is absent.
- The `sandbox` field is accepted only on Claude teammates. Only Claude has
  an OS sandbox horch can switch on per launch, and on any other harness the
  field would promise a boundary that never exists.
- A field that would make the harness exit at launch is refused, such as
  `tools:` on Prime, whose build refuses the tool flags.
- An `args` list must not end on a variadic flag. `args` is emitted right
  before the prompt, and a variadic flag would take the prompt as 1 more
  value.
- An `agy` teammate must not set a Gemini or Google API key. An `agy` child
  signs in with the operator's Google login, these keys bypass it, and the
  launch removes them from the child as well.
- A clean start also drops `disableBundledSkills`, so bundled skills come
  back. `setting_sources: []` must be paired with `disable_skills` when the
  intent is "no skills". `disable_skills` disables every skill, including
  the ones a plugin dir brings in, so it is never set alongside plugins.
- A plan-mode Claude worker must be able to leave plan mode, or it stalls.
  Claude denies beat allows, so naming `ExitPlanMode` in `allowed_tools` is
  not proof. `setting_sources: []` is: no settings file loads, so a
  `permissions.deny` written for an attended session cannot reach the
  worker.
- Every Codex worker briefing must carry the line "Run each horch ledger
  command alone." A `horch ledger` command after `;` or `&&`, or with a
  pipe, is not matched by the Codex execpolicy prefix rule. It then runs in
  the sandbox and cannot open the ledger.
