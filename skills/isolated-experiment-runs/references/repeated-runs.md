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
     --image <image>@sha256:<digest> --user <uid>:<gid>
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

## Clean up

Do this when the series is over, or when the user asks for it.

1. List the containers of this experiment. Both filters are required:

   ```text
   docker ps --all --filter label=research-run.owner=isolated-experiment-runs
     --filter label=research-run.experiment=<name>
     --format "{{.Names}} {{.Status}}"
   ```

2. For each name in this list, and for no other container:

   ```text
   docker stop <container>
   docker rm --volumes <container>
   ```

3. Run the list again. It must be empty.
4. Report what is still there: the results and records, the images
   (`docker image ls --digests`), and the `downloads/`, `data/` and
   `deps-<n>/` folders with their sizes. Delete one of these only when the
   user asks for that item.

Never use a `prune` command. It also removes things that belong to the user,
for example a stopped database container.
