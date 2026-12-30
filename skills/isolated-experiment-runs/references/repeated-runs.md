# Repeated runs in 1 container

Use this when the user tries variations, or when an automated loop starts many
iterations with the same packages.

## Create the container

1. Finish the package fetch and the offline install first. Nothing is
   downloaded into the container later.
2. Create an empty folder `out/<series>/`.
3. Print the command, with the experiment in the name:

   ```text
   python3 <tools>/docker_args.py keep --experiment <name> --id <series>
     --image <image>@sha256:<digest> --user <uid>:<gid> --records <records>
     --code <stage or project> --deps <deps folder> --out <out>/<series>
   ```

4. Save the printed line as `records/<series>.container.txt`, then execute it.
   It starts in the background and waits. The limits equal those of a single
   run, and the network is off for its whole life.

If Docker reports that the name exists, choose another `--id`. Do not remove
or reuse the container that has it.

## Start an iteration

Create `out/<series>/<iteration>/` on the host, then:

```text
python3 <tools>/run_limited.py --container research-<name>-<series>
  --seconds <limit> --log <records>/<series>-<iteration>.log
  --record <records>/<series>-<iteration>.json
  --created <records>/<series>.container.txt --lock <lock>/requirements.txt
  -- docker exec research-<name>-<series>
  python /code/train.py --lr 0.01 --save-dir /out/<iteration>
```

- Packages come from `/deps` each time, with no new installation.
- When the project folder is mounted directly, an edit on the host counts from
  the next iteration. When a stage is mounted, run
  `stage_copy.py copy <project> <stage> --refresh` after each edit. The
  container keeps running.
- All iterations can write to `/out`, so a later one could change an earlier
  result. When that matters, record a checksum of the result files after each
  iteration, or use single runs.
- `/tmp` keeps its content between iterations. Clear what you put there.
- After a timeout the container is stopped. `docker start <container>` brings
  it back with the same limits and an empty `/tmp`.

A new lock, image or limit needs a new container. So does a GPU that was not
granted at the start. Network access cannot be added here: use a single run
with its own approval.

For 5 learning rates, that gives 1 container, 5 `docker exec` calls, 5 result
folders and 5 records. The container is removed once, at the end.

## As the scoring command of a loop

The skill `metric-search-loop` measures with 1 frozen script. Create the container
above with `--experiment loop --id series` and a stage as `--code`. Then put this
function in that script in place of its `run_benchmark`:

```sh
EXPERIMENT='/absolute/path/of/experiments/loop'

run_benchmark() {
  id="a$(date +%Y%m%d%H%M%S)"
  python3 "$EXPERIMENT/tools/stage_copy.py" copy "$PROJECT_FOLDER" \
    "$EXPERIMENT/stage" --refresh >&2 || return 1
  mkdir "$EXPERIMENT/out/series/$id" || return 1
  python3 "$EXPERIMENT/tools/run_limited.py" --container research-loop-series \
    --seconds 3600 --log "$EXPERIMENT/records/$id.log" \
    --record "$EXPERIMENT/records/$id.json" \
    --created "$EXPERIMENT/records/series.container.txt" \
    -- docker exec research-loop-series python /code/score.py >&2
  code=$?
  cat "$EXPERIMENT/records/$id.log"
  return "$code"
}
```

- Set `EXPERIMENT`, the time limit of 1 attempt, and the scoring command after
  `docker exec research-loop-series`. Add `--lock` when packages were installed.
- Each attempt gets a fresh stage, so the container sees the newest edit. A scorer
  that writes files gets `"/out/$id"` as its output folder.
- Run `docker start research-loop-series` after a timeout, before the next attempt.

## Clean up

Do this when the series is over, or when the user asks for it.

1. Remove the containers of this experiment (`script-remove-containers.md`):

   ```text
   python3 <tools>/remove_containers.py <records> --experiment <name>
   ```

   It removes only containers whose id Docker wrote to `<records>`. Do not
   use `docker stop` or `docker rm` with a name or a label instead: a container
   of the user can carry the same labels.
2. Exit 0 means that none is left. After another exit, report what the script
   printed. Tell the user about each line "left alone, not started by this
   skill", and do not touch that container.
3. Report what is still there: the results and records, the images
   (`docker image ls --digests`), and the `downloads/`, `data/` and
   `deps-<n>/` folders with their sizes. Delete one of these only when the
   user asks for that item.

Never use a `prune` command. It also removes things that belong to the user,
for example a stopped database container.
