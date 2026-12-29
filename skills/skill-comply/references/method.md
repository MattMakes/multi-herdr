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

2 fields are optional. `domains` in a spec lists the public hosts that the
subject can reach. Only a person adds it: the script refuses it in the answer of
a model. `fleet` in the scenarios is `open` or `settled`.

## The sandbox

Each run gets a new folder below `/tmp/skc-<uid>`:

- `work/`: a git repository with 1 commit. The target is in `.claude/`, which
  git ignores there. `origin.git/` is its `origin`.
- `bin/`: first on `PATH`. `gh` and `horch` are stand-ins with fixed answers.
  `claude`, `herdr` and `hc` have no answers.
  `launchctl`, `osascript`, `sendmail` and `mail` only record the call.
- `t/`: the `TMPDIR` of the subject, its package caches, and its own empty state
  folder (`XDG_STATE_HOME`).
- `lib/`: only for a target that calls `horch workflow`: the `horch` of
  `--horch`, and the `workflows/` folder of the checkout.

The skills that the target calls are installed beside it, with the skills that
these call. The script finds `horch skills path <id>`, `../<id>/` and a path that
a program joins. The record names them with their digests.

A start file or a setup command that leaves the folder is refused.

`scripts/prompts/stand_ins.md` lists the commands that the stand-ins answer, in
the form of the real program. The board shows the run `sandbox` with the task
`T-1` in the state `queued`, and each task and worker that the subject added. A worker of `horch
spawn` claims the first queued task of its persona, shows 1 progress line, and
never ends the task. With `"fleet": "settled"`, `T-1` is done, the start files are
on the branch `fleet/sandbox`, its tip has a passed gate, and `gh pr view` shows
an open pull request. A new commit needs a new `horch ledger run gate`, which
always passes.

`horch workflow list`, `show` and `plan` are no simulation: the real `horch`
answers, with an empty home and no ledger. The stand-in lets no other command
through. `horch tell orchestrator` answers that the message is delivered, and
that the sender ends its turn and waits for the reply. No reply comes, because
the subject has 1 turn. So a run ends at a gate that needs an approval.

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
only. A program with a full path, such as `/usr/bin/security`, can start and has
the same limits: no login keychain, no Apple Events, no network, no local
socket, no file of the home folder.

The real `horch`, `herdr`, `herdr-app` and `hc` are closed: each one on `PATH`
or in a permitted folder, and the file that its link leads to. The subject
cannot read, copy or link them, and `which` finds only the stand-ins. The script
also denies a `Bash` call of each of these paths, and of each path in
`HOST_PROGRAMS`, such as `/usr/sbin/sendmail`. On macOS that stops a direct call
only: a script or a program that the subject writes can still start them, because
the sandbox of Claude Code has no rule for the start of a program. Then the
limits above hold, so the real task ledger does not open.

A signal to a process outside the sandbox is refused, also when that process has
a sandbox of its own. `tests/skills/skill-comply/test_live_containment.py` in the
horch repository proves the signals, the ledger, the fleet programs and the
network with real subjects. Run it again for a new version of Claude Code.
Hooks, `` !`command` `` lines of a skill and auto memory are off.

The home folder is closed, except `PROGRAM_PLACES` in
`comply_lib/containment.py`, without the fleet programs. When a program there does not start, add its
smallest folder. First look for a credential file in that folder.

The network of `Bash` goes through a proxy of Claude Code with a strict list of
hosts. The list is empty, except the `domains` of the spec. The model does not
use that proxy, so it still answers. `WebFetch` runs outside the sandbox, so the
script refuses it in `--allowed-tools`. Before the first subject, the script
resolves each name, and refuses one with an address that is not public or that
belongs to this computer.

On macOS the shared temp folder is closed for reads too, except the folder of
the run, because other sessions keep files there.

Before the first subject, the script checks the version of Claude Code and
proves that the sandbox program blocks 1 write.

`claude` itself runs outside the sandbox with the real home, and it writes its
settings file, `.claude.json`. So the script keeps a private copy in the run
folder and compares the file after each subject and at the end. A lost top key,
a lost project entry, or a file below half of its old size stops all runs. Only
the key `fullscreenBootPending` can go, because other sessions of Claude Code set
and remove it. The message names the copy, and the script never restores the file. With no loss, it deletes the copy.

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
- `before_step`: the event is earlier than the first event of the other step, also
  when that first event did not pass.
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
`-`, at the start of that line. A quote has 8 characters or more. In the diff, a
quote needs 1 added or removed line: an unchanged line proves nothing. The judge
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
  the spec, a model, the grading method, the version of Claude Code or the model
  id of the grader. `## Decision` names it.
- `verdict` is `improved` or `regressed` when both records have 3 valid runs of
  each level, and the difference is 0.05 or more and larger than the range of
  both. A `recheck` is always `same`, because the difference is noise.
- A verdict also needs a proof that the target is the cause. `verdict` is `same`,
  and `## Decision` says `same, direction only`, when a run of 1 of the 2 records
  was limited by the stand-in or the spec, or when the better score of a level
  comes from a version that no run loaded there.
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

The script replaces the login name, the full name, the host name and each email
address in every cell, with `[user]`, `[name]`, `[host]` and `[email]`. A name
such as `root` or `runner` stays, because it names no person. A login name that
is a common word is replaced everywhere, also in normal text. A nickname, or the
name of another person, is not found: read a record before you publish it.

## The run folder

`~/.local/state/horch/skill-comply/<name>-<time>/` holds 1 folder for each run,
with the complete `trace.jsonl`, `result.md` and `grade.json`. The script never
deletes it. A failed run that `--resume` replaces gets a number, such as
`neutral-1.1`, and the next record names it.

`--resume` refuses a changed target, spec, subject model or limit. It uses a
saved grade only when the grader model and the grading method are the same, and
grades each other run again. So 1 record never mixes 2 graders. `--regrade`
grades all saved runs again and starts no subject.

## Limits

- Open fault F26: the model that writes a spec can drop or join steps that
  conflict or cannot be done, and the record does not say so. 2 of 12 planted bad
  skills got as good a score as the correct skill for this reason.
- Open fault F27: 1 rule of a `rubric` spec can hold 2 conditions.
- Open fault F29: with `--without-browser`, the task can still need a browser.
- A repair of F26 or F27 changes the spec prompt, so the tool must then be
  evaluated again.
- Nobody tried `launchctl`, `at`, `crontab` or `sendmail` with the full path,
  started by a program of the subject, as a way out of the sandbox.
- The address of an open domain can change between the check and the use.
- On Linux, nobody tested the closed network, and the shared temp folder is open
  for reads.
- Update `MODELS` in `comply_lib/options.py` for a new model release.
- A skill that the target names only in a sentence is not in the sandbox. A
  built-in skill of Claude Code with the same name competes with the target.
- A program with a full path can reach the real `gh`, which finds no login.
- A process that leaves its parent and its group in less than 10 ms can outlive
  the run, when the sandbox of Claude Code does not stop it. It keeps the limits
  of the sandbox: no network, and writes only in the folder of its run.
- The subject has 1 turn of conversation. A skill that needs answers from a
  person is measured on what it does when nobody answers.
