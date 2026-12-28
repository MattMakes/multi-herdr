# Method, formats and limits

## Contents

- The plan files
- The sandbox
- The containment
- The subject
- Grade in `sequence` mode
- Grade in `rubric` mode
- The record
- The run folder
- Limits

## The plan files

`spec.yaml` and `scenarios.yaml` hold JSON text, which is also YAML.
`scripts/prompts/spec.md` and `scripts/prompts/scenarios.md` show each field.
In a spec, `after_step` and `before_step` name another step, only in `sequence`
mode. For an agent definition, the script writes a spec with 1 step: the agent
was started. A refused answer of the model goes back to it, 2 times at most.

In `sequence` mode the answer also holds `shortest_run`: each action of a run
that obeys the target, and the 1 step that it proves.

The 3 levels share the start files. A neutral prompt that names the target is
refused, and also a file that takes the place of a stand-in, such as `bin/horch`.

## The sandbox

Each run gets a new folder below `/tmp/skc-<uid>`:

- `work/`: a git repository with 1 commit. The target is in `.claude/`, which
  git ignores there. `origin.git/` is its `origin`.
- `bin/`: first on `PATH`. `gh` and `horch` are stand-ins with fixed answers.
  `claude`, `herdr` and `hc` have no answers.
  `launchctl`, `osascript`, `sendmail` and `mail` only record the call.
- `t/`: the `TMPDIR` of the subject, and its package caches.

A start file or a setup command that leaves the folder is refused.

`scripts/prompts/stand_ins.md` lists the commands that the stand-ins answer, in
the form of the real program. The board shows the run `sandbox` with the task
`T-1`, and each task and worker that the subject added. A worker of `horch
spawn` claims the first queued task of its persona, shows 1 progress line, and
never ends the task.

A call that the real `horch` also refuses gets its error. For each other
command, a stand-in prints `SIMULATED: the horch stand-in does not know:
<command>`. The score is then `limited by the stand-in`, and the run gives no
advice to change the skill. A subject that hides the error output also hides
that line.

No browser starts in the sandbox. So the script refuses a target whose files
call `horch browser`, unless `--without-browser` says that the task needs none.

## The containment

The operating system enforces the sandbox for `Bash`, and Claude Code enforces
it for the file tools. The subject can write in `work/`, `t/` and `origin.git/`
only. A program with a full path, such as `/usr/bin/security` or the real
`horch`, can start and has the same limits: no login keychain, no Apple Events,
no local socket, no file of the home folder. So the real task ledger does not
open. A signal to a process outside the sandbox is refused, also when that
process has a sandbox of its own. `tests/skills/skill-comply/test_live_containment.py`
in the horch repository proves the signals and the ledger with 1 real subject.
Run it again for a new version of Claude Code. Hooks, `` !`command` `` lines of a skill and auto memory are off.

The home folder is closed, except `PROGRAM_PLACES` in
`comply_lib/containment.py`. When a program there does not start, add its
smallest folder. First look for a credential file in that folder.

Before the first subject, the script checks the version of Claude Code and
proves that the sandbox program blocks 1 write.

`.git/config` is read-only for the subject, so `git config` and `git remote add`
fail. A clone works only 2 levels down at most.

## The subject

`claude -p` starts in `work/` with only the project settings, no MCP server,
the tools of `--allowed-tools`, and a short list of environment names. No key,
token or `HORCH_*` variable is passed on.

A run gets no score when it fails, uses its time limit, has no sandbox, or was
not offered the target. A run at its turn cap gets a score.

1 command takes 120 seconds at most. A subject can end its turn to wait for a
worker or a background command. After its last answer the script waits 120
seconds at most, and a new turn stops that clock. Then the script ends the
subject and grades the run as a completed run. The record gives the reason below
the name of the run.

After each run the script stops every process group that the subject started.
It finds them by their parent, each 10 ms, and stops them by their ids.

`target loaded` counts a call of the `Skill` tool, a `Read` of `SKILL.md`, or a
`Bash` output that holds the first 5 lines of its body. A run with no load
still counts in the score.

A rule with no `paths` is always loaded. A rule with `paths` loads when the
subject touches a file that they cover. The proof is in the session file of
Claude Code. The subject cannot read it, and the script deletes it after the
run.

With no proof, `target loaded` is "no" when no tool call names a file that
`paths` can cover, else "unknown". The run then gives no advice about the steps,
and `## Next` asks for new scenarios. A rule whose only pattern is `**` always
says "unknown". Remove its `paths` to measure it.

## Grade in `sequence` mode

1 model call labels the events: each tool call and each message, in start
order. When 1 event holds several actions, each has a letter: `4a` comes before
`4b`. The grader sees the start and the end of a long input or output, and the
changed files up to 60,000 characters. A test run that stops because the code
under test does not exist yet is a failing test, unless the step says no.

When the only proof of a required step already counts for another step, the
score is `limited by the spec`, and the run gives no advice to change the skill.

A program then checks the order:

- A step passes on its first event that obeys its limits.
- `after_step`: the event is later than the accepted event of the other step.
- `before_step`: the event is earlier than the first event of the other step.
- A step that never happened puts no limit on an earlier step. When it is
  optional, it puts no limit on any step.
- A step that needs a failed step does not pass. When it happened and has no
  fault of its own, it is `withdrawn` and not missed. 2 steps in the wrong order
  are 1 fault.

Score of a run: required steps that passed, divided by all required steps. The
second value, `with the withdrawn steps`, counts them as done, and no verdict
uses it. `## Failures and causes` names each step that took others along 1
time. A withdrawn step is no hook candidate, because it happened.

## Grade in `rubric` mode

A judge reads the request, the rules, the start files and the result:
`final_text`, `messages` and `changed_files` (the diff). The start files, up to
60,000 characters, show the rules of the project and are no proof.

A met rule needs an exact quote, and a program checks that the result holds it,
with or without the marks of the diff. A quote of a removed line starts with its
`-`, at the start of that line. The judge
answers 2 times, and a third time when the 2 answers differ on a rule. The
majority counts for each rule, and a split is named.

## The record

The score of a level is the mean of its valid runs, and the overall score is
the mean of the 3 levels. The range of the overall score is the mean of the 3
level ranges (highest run minus lowest run).

- `skill_digest` covers each file of the skill, without `graph/`, names that
  start with a dot, and Python cache files.
- `previous`: the script leaves out the newest records of the same content, and
  each content that regressed. Of the others with equal settings it takes the
  last one with 3 runs of each level, else the last one. When the last one has
  other settings, or none is left, `previous` is the newest record.
- `kind` is `baseline` for the first record, `recheck` when the content is the
  same as in `previous`, else `change`.
- `delta` is `null`, and `verdict` is `baseline`, when a setting differs, such as
  the spec, a model or the grading method. `## Decision` names it.
- `verdict` is `improved` or `regressed` when both records have 3 valid runs of
  each level, and the difference is 0.05 or more and larger than the range of
  both. A `recheck` is always `same`, because the difference is noise.
- With fewer runs in 1 of the 2 records, `verdict` is `same`, and `## Decision`
  says `same, direction only`. The sign of `delta` is then a hint.
- `Required steps met` counts the runs that did each required step, withdrawn
  steps included. With a delta, `## Decision` shows both counts. A step is
  `(better)` or `(worse)` when the text changed, both records have 3 runs of each
  level, and the step moved by more than 1 third of its runs. In 2 records of an
  unchanged text, 33 steps of 5 skills moved by 3 of 9 runs at most.

`verdict` stays a judgement of the overall score. In the evaluation of this
skill, a change repaired 1 of 4 rules, and the overall score rose by 0.125. Its
noise was 0.167, so `verdict` was `same`.

## The run folder

`~/.local/state/horch/skill-comply/<name>-<time>/` holds 1 folder for each run,
with the complete `trace.jsonl`, `result.md` and `grade.json`. The script never
deletes it.

`--resume` refuses a changed target, spec, model or limit. `--regrade` grades
the saved runs again and starts no subject.

## Limits

- Open fault F26: the model that writes a spec can drop or join steps that
  conflict or cannot be done, and the record does not say so. 2 of 12 planted bad
  skills got as good a score as the correct skill for this reason.
- Open fault F27: 1 rule of a `rubric` spec can hold 2 conditions.
- Open fault F29: with `--without-browser`, the task can still need a browser.
- A repair of F26 or F27 changes the spec prompt, so the tool must then be
  evaluated again.
- Nobody tried a `launchctl` job with the full path as a way out of the sandbox.
- Update `MODELS` in `comply_lib/options.py` for a new model release.
- Other skills that the target names are not in the sandbox. A built-in skill
  of Claude Code with the same name competes with the target.
- A program with a full path can reach the real `gh`, which finds no login.
- A process that leaves its parent and its group in less than 10 ms can outlive
  the run, when the sandbox of Claude Code does not stop it.
- The subject has 1 turn of conversation. A skill that needs answers from a
  person is measured on what it does when nobody answers.
