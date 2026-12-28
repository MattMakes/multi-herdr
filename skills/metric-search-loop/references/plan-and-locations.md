# Plan and locations

## Lookups allowed before approval

These only inspect the machine. Run the ones you need to build the list of
locations.

| Question | Lookup |
|---|---|
| Is this a git project? | `git rev-parse --is-inside-work-tree` |
| Does Docker answer? | `docker version --format "{{.Server.Version}}"` prints a version |
| Which images are local? | `docker image ls --digests` |
| Is the Modal client present? | `command -v modal` |
| Is it set up? | `test -n "$MODAL_TOKEN_ID"`, `test -n "$MODAL_ACCESS_TOKEN"` or `test -s "$HOME/.modal.toml"` succeeds |
| Is the RunPod client present? | `command -v runpodctl` |
| Is it set up? | `test -n "$RUNPOD_API_KEY"` or `test -s "$HOME/.runpod/config.toml"` succeeds |

Never print one of these variables, and never open a client's credential file.

If the requester asks for a hosted option whose client is absent or not set up, say
which of the two it is and ask for a different location. Do not install the client,
and do not ask anyone to send you a key.

## Locations

| Location | How | Watch for |
|---|---|---|
| This folder | Run in place | Edits are visible to anyone using the folder |
| New git branch | `git switch -c <name>` after the restore point exists | State files show as untracked. Make no commits. |
| Virtual environment | `python3 -m venv --system-site-packages <folder>`, placed in the restore folder | Isolates packages, not files |
| Docker container (recommended) | The command below, with an image that is already local | The scorer sees only the folder that you mount |
| Modal | The scoring command calls the `modal` client | Costs money, so it is behind the paid gate |
| RunPod | Create one machine with `runpodctl`, then work over `ssh` | Costs money until it is removed, so it is behind the paid gate |

This skill installs and fetches nothing, and it never adds a package to the system
Python. If a package or an image is missing, name it and ask the requester to
provide it or to pick another location.

### The container command

Put this command in the runner in place of `./approved-benchmark`:

```sh
docker run --rm --pull never --name metric-loop-<slug> \
  --network none \
  --cap-drop ALL --security-opt no-new-privileges=true \
  --read-only --tmpfs /tmp:rw,nosuid,nodev,size=512m \
  --memory 4g --memory-swap 4g --cpus 2 --pids-limit 256 \
  --user "$(id -u):$(id -g)" --env HOME=/tmp \
  --env HTTP_PROXY= --env http_proxy= --env HTTPS_PROXY= --env https_proxy= \
  --env FTP_PROXY= --env ftp_proxy= --env NO_PROXY= --env no_proxy= \
  --env ALL_PROXY= --env all_proxy= \
  --mount "type=bind,source=<absolute project folder>,target=/work,readonly" \
  --workdir /work \
  <image>@sha256:<digest> <scoring command>
```

- Mount only the folder that the scorer needs. Never mount the home folder, a folder
  above it, or the Docker socket. If the folder holds a `.env` file, a key or another
  secret, mount a smaller folder or ask the requester to move the secret.
- Pass a variable only as `--env NAME=value`, and only one that the requester named.
  `--env NAME` without a value copies the value from the host. The empty proxy
  variables stop Docker from adding the ones in its own settings.
- A scorer that writes files writes them to `/tmp`. A network, a GPU or a higher limit
  needs a yes.
- Killing the runner does not stop the container. After a timeout, run
  `docker stop metric-loop-<slug>`. If `docker run` failed because the name is in use,
  that container is not yours: leave it alone and pick another name.

Advice when a hosted option is on the table:

- **Modal** fits GPU-heavy scoring in which each run starts clean and leaves nothing
  behind.
- **RunPod** fits scoring that reuses stored files between runs, has a big dataset,
  or needs a shell on the machine.
- Either one can bill the requester's account. Say this before they choose.

## The paid gate

Stop here before any command that creates, starts, restarts or resizes a paid
resource: `modal run`, `modal deploy`, `modal volume create`, and `runpodctl pod` with
`create`, `start`, `restart` or `update`. A plan that names a hosted location is not
yet permission to spend. Send these lines, each with a real value:

- Command that starts the cost
- Credential: which account login or variable the client will use, by name only
- Machine: GPU or CPU type, and count
- Price per hour, and where you got the figure. `modal billing rates` and
  `runpodctl gpu list` print prices and start nothing
- Expected cost: price times expected hours, plus storage
- Stop command: `modal app stop <app-id> --yes`, or `runpodctl pod stop <pod-id>` and
  `runpodctl pod delete <pod-id>`
- Spending limit

A general "go ahead" does not cover this. The yes must cover the expected cost and
the spending limit. If you cannot find the price, say so and ask for it. Create
nothing until then. If the machine or the limit changes, pass the gate again.

## Plan template

```text
PLAN: <goal>

Scoring command:   <command>
Metric:            <name> in <unit>, <higher|lower> is better
Score is read from: <the output line that holds it>
Files I may edit:  <paths>
Location:          <choice>

Limits
  Attempts:            <n, suggested 20>
  Total time:          <duration>, at most <duration> per attempt
  Spending:            <amount, or "nothing paid is used">
  Failures in a row:   <n, suggested 3>
  A failure is a crash, a timeout or an unreadable score.
  A scored attempt that loses is not a failure.

Files I will create: experiment-loop.sh (runner), experiment-loop.jsonl (log), experiment-loop.md (notes)
Restore folder:      ai_docs/research/<slug>/experiments/restore/
How I roll back:     I copy touched files before each attempt, and put those
                     copies back if the attempt does not win.

Hosted option (omit if unused)
  Credential: <name only>   Machine: <type>
  Price/hour: <amount>      Expected cost: <amount>
  Stop command: <command>   Yes to the cost: <date, or pending>
```

## Run on a hosted machine

1. After the yes of the paid gate, create one resource with a recognisable name,
   such as `metric-loop-<date>`. Write its name and id in `experiment-loop.md` at
   once.
   - RunPod: `runpodctl pod create --name <name> --image <image>:<exact tag>
     --gpu-id "<GPU id>" --gpu-count <n> --container-disk-in-gb <n>`. Then
     `runpodctl ssh info <pod-id>` prints the `ssh` command.
   - Modal: the scoring command is `modal run <file>`, without `--detach`. Set
     `timeout`, `startup_timeout`, `retries=0` and `max_containers=1` in the file.
2. Send only the files that the scorer needs. Leave out key files and `.env` files.
3. Keep the state files and the restore folder on the local machine.
4. After each run, bring the score and its supporting output back before you
   decide. Add the cost so far to the log record.
5. Stop when the cost so far plus one more attempt would pass the spending limit.

Client subcommands differ between versions. Read the client's own `--help` before
you create or remove anything.

## Clean up

Do this whenever the loop ends: finished, stopped, interrupted or broken.

1. Copy back the results that the log and the report need.
2. Stop the resource whose id you wrote down: `modal app stop <app-id> --yes`, or
   `runpodctl pod stop <pod-id>`. Leave every other resource on the account alone,
   also when its name looks similar.
3. Check that it is gone or stopped, with `modal app list` or
   `runpodctl pod get <pod-id>`. The disk of a stopped RunPod machine still costs
   money, so say so. `runpodctl pod delete <pod-id>` ends that cost and destroys the
   disk: do it only if the yes covered it.
4. Record the final state in `experiment-loop.md`.

If step 2 or step 3 fails, tell the requester right away, before the report:

```text
WARNING: I could not confirm that <resource name, id> on <provider> is shut down.
It may still be costing money. Last known state: <state>.
Check it in the provider's console.
```
