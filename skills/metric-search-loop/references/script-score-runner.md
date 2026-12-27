# Script: score runner

The block below is the template for `experiment-loop.sh`. Copy it to the folder of
the loop, then change 3 things to match the plan:

1. Set `METRIC_NAME` to the label that stands before the score in the output. Put a
   backslash before each `/`, `.`, `*`, `[` or `\` in it, as in `tokens\/s`.
2. Set `PROJECT_FOLDER` to the absolute path of the folder in which the scoring
   command runs.
3. Replace the line `./approved-benchmark` with the scoring command.

After the baseline, do not change the file again.

The runner changes to `PROJECT_FOLDER` first, so that every run sees the same paths.
It shows the output of the command and ends with 1 status line:

| Last line | Exit code | Meaning |
|---|---|---|
| `status=ok score=<number>` | 0 | Use this score |
| `status=command-failed exit=<code>` | The code of the command, or 1 when `PROJECT_FOLDER` is absent | Crash |
| `status=no-score` | 3 | The command finished, but no number was found |

Read the last line, not only the exit code, because a command can itself exit
with 3.

It reads scores of the form `name: 0.71` or `name = 0.71`, 1 per line, and takes
the last match. It treats `nan`, `inf` and values with an attached unit as no
score. If the benchmark prints another format, agree the change to `find_score`
with the requester. If the benchmark writes its score to standard error, add
`2>&1` to the command.

The output appears when the command ends. A call that you cut off at its time limit
shows only what went to standard error.

```sh
#!/bin/sh
METRIC_NAME='score'
PROJECT_FOLDER='/absolute/path/of/the/project'

run_benchmark() {
  ./approved-benchmark
}

find_score() {
  sed -n "s/^[[:space:]]*${METRIC_NAME}[[:space:]]*[:=][[:space:]]*\([^[:space:]]*\)[[:space:]]*\$/\1/p" | tail -n 1
}

is_number() {
  printf '%s\n' "$1" | grep -Eq '^[-+]?([0-9]+[.]?[0-9]*|[.][0-9]+)([eE][-+]?[0-9]+)?$'
}

if ! CDPATH= cd -- "$PROJECT_FOLDER"; then
  echo "status=command-failed exit=1"
  exit 1
fi

output=$(run_benchmark)
code=$?
printf '%s\n' "$output"

if [ "$code" -ne 0 ]; then
  echo "status=command-failed exit=$code"
  exit "$code"
fi

score=$(printf '%s\n' "$output" | find_score)
if is_number "$score"; then
  echo "status=ok score=$score"
else
  echo "status=no-score"
  exit 3
fi
```
