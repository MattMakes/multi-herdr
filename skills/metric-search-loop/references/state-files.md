# State files

The 3 files live in `ai_docs/research/<slug>/experiments/`. Create them when the plan
is complete. Their names are fixed, so that a later session can find them.

| File | Holds |
|---|---|
| `experiment-loop.md` | Approved plan, progress notes, next idea |
| `experiment-loop.jsonl` | One JSON object per line: the baseline, then each attempt |
| `experiment-loop.sh` | The frozen runner, from `script-score-runner.md` |

## experiment-loop.md

```markdown
# Session: <goal>

## Approved plan
<the plan as approved, with the date of approval>

## Restore point
<path of restore/original/, and the commit hash in a git project>

## Hosted resource
<none, or provider, name, id and last confirmed state>

## Progress
- Baseline: 212 ms.
- Attempt 1: cached the tokenizer. 190 ms, kept.
- Attempt 2: bigger read buffer. 231 ms, rejected.

## Next idea
<one sentence>
```

Append to `Progress` after the baseline and after each notable result. Replace the
text under `Next idea`. Change the plan section only when the requester approves a
new plan, and keep the old one below it.

## experiment-loop.jsonl

| Field | Value |
|---|---|
| `attempt` | 0 for the baseline, then 1, 2, 3 |
| `kind` | `baseline`, `attempt` or `repeat` |
| `time` | Start time, ISO 8601 |
| `hypothesis` | One sentence, or null for the baseline |
| `files` | Paths this attempt edited |
| `settings` | Object with the values that define the variant |
| `seed` | The seed, or null if there is none |
| `score` | A number, or null when there is no usable score |
| `unit` | Unit of the score |
| `evidence` | The output lines that show the score or the error, redacted |
| `decision` | `baseline`, `kept`, `rejected`, `failed` or `repeat` |
| `reason` | Why: the comparison made, or what broke |
| `best_kept` | Best kept score after this record |
| `seconds` | Duration of the measurement |
| `cost` | Money spent on this attempt, or null |
| `repeat_of` | Attempt number, only for a repeat |

Example, shown for a goal of lower latency:

```json
{"attempt":0,"kind":"baseline","time":"2030-01-05T10:00:00Z","hypothesis":null,"files":[],"settings":{"buffer":64},"seed":null,"score":212,"unit":"ms","evidence":"latency: 212","decision":"baseline","reason":"unmodified project","best_kept":212,"seconds":31,"cost":null}
{"attempt":1,"kind":"attempt","time":"2030-01-05T10:06:00Z","hypothesis":"Caching the tokenizer removes repeated setup.","files":["search.py"],"settings":{"buffer":64,"cache":true},"seed":null,"score":190,"unit":"ms","evidence":"latency: 190","decision":"kept","reason":"190 beats 212","best_kept":190,"seconds":29,"cost":null}
{"attempt":2,"kind":"attempt","time":"2030-01-05T10:11:00Z","hypothesis":"A bigger buffer cuts read calls.","files":["search.py"],"settings":{"buffer":512,"cache":true},"seed":null,"score":231,"unit":"ms","evidence":"latency: 231","decision":"rejected","reason":"231 loses to 190","best_kept":190,"seconds":33,"cost":null}
```

Rules:

- Add lines at the end. Never edit, reorder or delete one.
- Escape line breaks inside values, so that one record stays on one line.
- A repeat counts toward the attempt limit.
- A new scorer means a new `baseline` record. Give it the next free number, and
  compare later attempts only with it.

## Work out the limits from the log

- Attempts used: records of kind `attempt` or `repeat`.
- Time used: the elapsed time of this session, plus the time that earlier sessions
  used according to `time` and `seconds`.
- Spending: sum of `cost`, plus idle time of a hosted machine.
- Failures in a row: count back from the last record until one is not `failed`.

With a failure limit of 3, crashes in attempts 4, 5 and 6 end the loop after
attempt 6, even if the attempt limit is 20.

## Restore folder

```text
ai_docs/research/<slug>/experiments/restore/
  original/            in-scope files before the session: the restore point
  attempt-1/before/    touched files as they were when attempt 1 began
  attempt-1/after/     the same files right after the edit
  kept/                the kept files, made by kept-change.sh when the loop ends
```

Keep the relative paths inside each folder. When the requester adds an existing file
to the scope, copy it to `original/` before you edit it. The folder is not a state
file: a wipe gives it another name and does not delete it.
