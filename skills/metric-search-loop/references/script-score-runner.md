# Script: score runner

The first block is the template for `experiment-loop.sh`. Copy it to the workspace,
then change 2 things to match the approved plan:

1. Set `METRIC_NAME` to the label that stands before the score in the output. Put a
   backslash before each `/`, `.`, `*`, `[` or `\` in it, as in `tokens\/s`.
2. Replace the line `./approved-benchmark` with the scoring command.

After the baseline, do not change the file again.

The runner starts in its own folder, so that every run sees the same paths. It
shows the output of the command and ends with 1 status line:

| Last line | Exit code | Meaning |
|---|---|---|
| `status=ok score=<number>` | 0 | Use this score |
| `status=command-failed exit=<code>` | The code of the command | Crash |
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

run_benchmark() {
  ./approved-benchmark
}

find_score() {
  sed -n "s/^[[:space:]]*${METRIC_NAME}[[:space:]]*[:=][[:space:]]*\([^[:space:]]*\)[[:space:]]*\$/\1/p" | tail -n 1
}

is_number() {
  printf '%s\n' "$1" | grep -Eq '^[-+]?([0-9]+[.]?[0-9]*|[.][0-9]+)([eE][-+]?[0-9]+)?$'
}

CDPATH= cd -- "$(dirname -- "$0")" || exit 1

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

## Test

The second block tests the template. Its argument is the path of the extracted
first block. It writes only to the folder that holds that file.

```sh
#!/bin/sh
template=$1
folder=$(CDPATH= cd -- "$(dirname -- "$template")" && pwd) || exit 1
runner=$folder/experiment-loop.sh
failures=0

check() {
  label=$1
  benchmark=$2
  want_code=$3
  want_line=$4
  printf '%s\n' "$benchmark" > "$folder/bench.sh"
  sed 's|^  \./approved-benchmark$|  sh ./bench.sh|' "$template" > "$runner"
  got=$(cd / && sh "$runner" 2>/dev/null)
  got_code=$?
  got_line=$(printf '%s\n' "$got" | tail -n 1)
  if [ "$got_code" -eq "$want_code" ] && [ "$got_line" = "$want_line" ]; then
    echo "ok: $label"
  else
    echo "FAIL: $label (exit $got_code, last line: $got_line)"
    failures=$((failures + 1))
  fi
}

check 'reads a score' 'echo "score: 0.71"' 0 'status=ok score=0.71'
check 'takes the last match' 'echo "score=1"; echo "score = 2"' 0 'status=ok score=2'
check 'accepts sign and exponent' 'echo "score: -1.5e-3"' 0 'status=ok score=-1.5e-3'
check 'passes on a crash code' 'echo "score: 9"; exit 7' 7 'status=command-failed exit=7'
check 'reports missing score' 'echo "done"' 3 'status=no-score'
check 'refuses nan' 'echo "score: nan"' 3 'status=no-score'
check 'refuses an attached unit' 'echo "score: 190ms"' 3 'status=no-score'
check 'ignores a longer name' 'echo "best_score: 5"' 3 'status=no-score'
check 'ignores standard error' 'echo "score: 4" >&2' 3 'status=no-score'

[ "$failures" -eq 0 ] || exit 1
echo 'all checks passed'
```
