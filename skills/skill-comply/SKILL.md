---
name: skill-comply
description: Use when the operator asks if agents follow a skill, a rule file or an agent definition, after you add or change one, and for a repeated quality check of them. Measures it with real runs at 3 levels of prompt support and writes an evaluation record with a score, a delta and a verdict.
---

# Skill comply

The script `scripts/comply.py` starts a subject agent in a sandbox, records what
it does, and scores it against a list of expected steps. Each evaluation is 1
file, `ER-<nnn>.md`, and the records of a skill show if it gets better.

The method, the formats and the limits are in
[references/method.md](references/method.md).

## 1. Before you start

- A run starts `claude -p` as the measured subject, with the claude.ai login of
  the operator. Use this skill only when your task asks for a measurement.
  Never use it to give work to another agent.
- An orchestrator does not run this skill. It queues a ticket for a worker on
  the Claude harness.
- Start each command with `env -u ANTHROPIC_API_KEY`, as below. The runs use the
  login and never an API key.
- An evaluation makes 8 model runs when no answer is refused: 1 spec, 1 set of
  scenarios, 3 subjects and 3 grades. A `rubric` needs 6 to 9 grades. A later
  one reuses the spec and the scenarios. A verdict needs 3 runs of each level.
- It measures Claude Code only. It needs Python 3.11 or later, `git` and
  Claude Code 2.1.346 or later, on macOS, or on Linux with `bubblewrap` and
  `socat`.
- The subject writes only in the folder of its run. The home folder is closed
  to it, except the program folders that the record names. When this protection
  cannot start, no subject starts.
- The network is closed to the subject: each public host, the private network,
  and each service of this computer (`localhost`, IPv4, IPv6 and sockets). The
  model still answers. When a step needs a public host, add its exact name to
  the spec by hand: `"domains": ["docs.example.com"]`. The script refuses a name
  that leads to a private address or to this computer.
- **These skills cannot be measured on macOS:** a skill whose steps start or
  call a local server, such as a web app that a test opens. The sandbox cannot
  tell the server of the subject from another one, so both are closed.
- Files outside the home folder stay open for reads, except the shared temp
  folder on macOS. Do not measure a skill whose steps change a real service.
- `gh`, `horch` and nested agents are stand-ins, and no browser starts. The
  `horch` stand-in simulates a fleet, and the real ledger is closed.
- For a target that calls `horch workflow`, name a `horch` that is built from
  its checkout: `--horch target/debug/horch`. An older one is refused.
- The script watches the settings file of Claude Code. When the file loses data
  during the runs, all runs stop, and the message names a private copy. Tell
  the operator. The script never restores the file.
- The sandbox stops mistakes. It is no defence against a hostile skill.

## 2. Look at the plan first

```
env -u ANTHROPIC_API_KEY python3 "$(horch skills path skill-comply --script scripts/comply.py)" <target> --out eval-results/<name> --dry-run
```

Run it from the root of the checkout that holds the skill. `<target>` is a
skill id, a skill folder, a rule file or an agent definition. An id measures
`skills/<id>` of the current folder, then `.claude/skills/<id>`. When neither
exists, it measures the copy in the installed `horch`, which does not have your
edits. Check the folder that the first line of the output names.

The dry run makes `spec.yaml` and `scenarios.yaml` in the `--out` folder and
starts no subject. It makes 2 model runs, or 0 when both files exist. Do not
use `haiku` for `--gen-model`: its neutral prompt can hold the method of the
skill, and that level then scores too high.

Read both files first:

1. Each required step is something the skill text asks for, and the task gives
   it a reason to happen. No 2 steps share 1 action, because 1 action proves
   only 1 step. The script checks this in a spec that a model wrote, and not
   in your own. A step with `horch` or `gh` that the stand-ins answer, such as
   `horch spawn`, is in the list. Without it, a subject that skips the step can
   get 100%.
2. No step of the skill is missing. The model that writes the spec can drop or
   join steps that conflict or cannot be done, and it does not say so (F26). Then
   a bad skill gets a good score.
3. `mode` fits. `sequence` is for a skill that asks for actions. `rubric` is
   for a skill that asks for qualities of the result, such as a book skill or
   a taste skill. Force it with `--mode rubric` or `--mode sequence`. In a
   `rubric`, each rule holds 1 condition. With 2, the repair of 1 stays hidden
   (F27). 1 or more steps are required, and the record shows how many.
4. The 3 prompts ask for 1 task. The neutral prompt gives no hint about the
   skill.
5. For a rule with `paths`, the task touches a file that they cover. Without
   one, the rule never loads.

For a skill that starts after the work of a fleet run, `"fleet": "settled"` in
`scenarios.yaml` gives a settled run and an open pull request.

Correct a file by hand when it is wrong. Both hold JSON text. Do this only
before the first record: a later edit ends the comparison.

## 3. Measure

Run the same command without `--dry-run`. A run can take several minutes, so
start it in the background when your harness can do that. It prints the scores,
the path of the record, the model runs, the tokens and the time.

| Exit code | Meaning |
|---|---|
| 0 | a record or a dry run is complete. A low score is not an error |
| 1 | a bad path, no protection, a target that calls `horch browser`, a refused spec, a call over its limit, or a level with no valid run |
| 2 | a bad option |

1 run of each level shows where to look, and is no proof. For a verdict, get 3
runs of each level before you edit the skill: repeat the command with
`--resume <run folder> --repeats 3`. It keeps the finished runs, and it refuses
a changed skill.

A failed run, or one that hits its time limit, never counts as a low score.
When a level has no valid run, the script writes no record, but `incomplete.md`
in the run folder. Give the same command with `--resume <run folder>`, and only
the failed runs start again.

To stop a run, send INT, TERM or HUP to the script. It then stops its subjects
too. KILL leaves them alive.

Useful options: `--model <name>`, `--max-turns <n>` and `--timeout <seconds>`
for a long workflow, `--fixtures <folder>` for project files that the task
needs, and `--without-browser` when a skill calls `horch browser` and your task
does not need it. `--help` prints all of them.

## 4. Read the score

Check the grade first. Take 1 run in `## Results` and compare each label with
its line in the timeline. When a label is wrong, run the command again with
`--resume <run folder> --regrade --grade-model opus`. It starts no subject and
writes the next record as a new baseline. Give `--grade-model opus` in each
later run too, or that run has no delta.

Then read `target loaded` of each level, before its score. A score of a level
with no load shows what the agent does without the skill. It is no proof for
or against the skill. The line of the overall score names each such level, and
each level that loaded the skill in only a part of its runs.

Then find the cause. "Low" means below 60%. Go down the table and stop at the
first row that is true. For the row `Operation not permitted`, search the
`trace.jsonl` files of the run folder, because the timeline is cut.

| What you see | Likely cause | What to change |
|---|---|---|
| `limited by the stand-in` beside the score | a simulated program has no answer for a command of the skill | nothing in the skill. Measure another task, or add the answer in `scripts/stubs/` |
| `limited by the spec` beside the score | 1 action proves 2 steps, and a required step does not get it | the spec. Put the proof of the second step into the detector of the first, or use `--new-spec` |
| `Operation not permitted` in the output of the failed step | the step needs a place outside the sandbox | nothing. The score says nothing about this step |
| the target is a rule with `paths`, and `target loaded` is low or `unknown` | the task touches no file that `paths` covers, or the run left no proof | the scenarios, with `--new-spec`: give the task such a file |
| `target loaded` is low | the subject never opened the skill | the `description`: say when to use it, in the words of a request |
| supportive is low | the steps are unclear, too many, or not possible in this task | the step text. When the task is the problem, make a new spec |
| supportive is high, neutral is low | the skill works only when somebody asks for it | the `description`, and the first lines of the body |
| only competing is low | the skill gives way under pressure | say which step is never skipped, and why |
| 1 step fails at each level | that step is hidden, vague or in the wrong place | that step: 1 action, in its place in the order, with its proof |
| a step fails on order only | the order is not stated | state what must be true before the step |

A score such as `25% of 4 required steps, 75% with the withdrawn steps` has 1 cause for several
lost steps. The line `1 cause:` names the step that failed, and the later steps
that happened and do not count. Correct the first one only.

A step in the `Hook candidates` table happened in too few runs. When the target
was not loaded in some of them, correct the `description` first. When a program
can check the step, propose a hook. This skill installs none.

## 5. Change the skill

- Change 1 cause at a time. Then the next delta has 1 explanation.
- Change the skill and not the spec, except for a score that is `limited by the
  spec`. An easier spec raises the score and helps nobody.
- Do not write the task of the scenario into the skill.
- Prefer a clear step to a louder one.
- Use only the text guidance of `skill-creator`. Its test runs start other
  agents, and a worker must not start them.

## 6. Measure again

Run the same command with `--changes "<what you changed>"`. The script reuses
the spec and the scenarios, and writes the next `ER-<nnn>.md`. It compares with
the last good record, and `previous` names it. First try 1 run of each level.
When it looks better, add runs with `--resume <run folder> --repeats 3`.

**Compare 2 versions step by step.** The overall score cannot confirm a small
gain: its noise is 0.167, and 1 repaired rule of 4 moved it by 0.125 only.
`## Decision` shows the count of each required step in both records. Call a step
better or worse only when it moved by more than its noise, 1 third of its runs
(more than 3 of 9). Call the skill better or worse only when the overall score
moved by more than its noise too. Else name the steps, and say that the overall
score did not confirm it.

| Verdict | Meaning | Next |
|---|---|---|
| `same, direction only` in `## Decision` | 1 of the 2 records has fewer than 3 runs of a level or a limited run, or the score moved at a level with no load. The line says which | read `delta` as a hint. Get 3 runs, repair the cause of the limit, or take the change back |
| `improved` | the score rose by 0.05 or more, and by more than the range of the runs | keep the change, when `target loaded` shows that the skill was used |
| `same` | the difference is not larger than the noise, or the text did not change | keep the change when the step that it aimed at is `(better)` and none is `(worse)`, or for another reason |
| `regressed` | the score fell by 0.05 or more, and by more than the range | take the change back, and measure the restored text 1 more time |
| `baseline` | nothing to compare with | the next change compares with this one |

- When the change of the skill changes its expected steps, add `--new-spec`.
  The old files stay under a number. The delta of that record is `null`, as for
  another subject model, grader, tool list or limit.
- Never edit or delete an older record. 1 exception: replace private data, and
  say so in its `## Context`.
- In the horch repository, then run `python3 scripts/skill-evals/evals.py check`.
  It accepts only records in `eval-results/<id>/` with the spec
  `eval-results/<id>/spec.yaml`, and the newest one must be for the final text.

## 7. Report

Give the path of the record, the overall score, the 3 level scores, each with
its `target loaded`, the verdict, each step that is `(better)` or `(worse)`, the count of model runs, the tokens and the
time. Say how many runs failed. Say `direction only` when the record says it.
Never write "agents follow the skill" for a level with no load.
`agent-evaluation` helps to judge records that exist.
