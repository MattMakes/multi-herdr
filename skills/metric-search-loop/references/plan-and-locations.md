# Plan and locations

## Lookups allowed before approval

These only inspect the machine. Run the ones you need to build the list of
locations.

| Question | Lookup |
|---|---|
| Is this a git project? | `git rev-parse --is-inside-work-tree` |
| Is Docker present? | `command -v docker` |
| Is the Modal client present? | `command -v modal` |
| Is it set up? | `test -n "$MODAL_TOKEN_ID"` or `test -s "$HOME/.modal.toml"` succeeds |
| Is the RunPod client present? | `command -v runpodctl` |
| Is it set up? | `test -n "$RUNPOD_API_KEY"` succeeds |

Never print either variable, and never open a client's credential file.

If the requester asks for a hosted option whose client is absent or not set up, say
which of the two it is and ask for a different location. Do not install the client,
and do not ask anyone to send you a key.

## Locations

| Location | How | Watch for |
|---|---|---|
| This folder | Run in place | Edits are visible to anyone using the folder |
| New git branch | `git switch -c <name>` after the restore point exists | State files show as untracked. Make no commits. |
| Virtual environment | `python3 -m venv --system-site-packages <folder>`, placed in the restore folder | Isolates packages, not files |
| Docker container | `docker run --rm --pull=never` with the project mounted and an image that is already local | Add `--network none` unless the scorer needs a network |
| Modal | The scoring command calls the `modal` client | Costs money |
| RunPod | Create one machine with `runpodctl`, then work over `ssh` | Costs money until it is removed |

This skill fetches nothing. If a package or an image is missing, name it and ask
the requester to provide it or to pick another location.

Advice when a hosted option is on the table:

- **Modal** fits GPU-heavy scoring in which each run starts clean and leaves nothing
  behind.
- **RunPod** fits scoring that reuses stored files between runs, has a big dataset,
  or needs a shell on the machine.
- Either one can bill the requester's account. Say this before they choose.

## Extra approval for hosted options

Put each of these lines in the plan, with a real value:

- Credential: which account login or variable the client will use, by name only
- Machine: GPU or CPU type, and count
- Price per hour, and where you got the figure
- Estimated total: price times expected hours
- Spending limit

A general "go ahead" does not cover this. The approval must name all five:
credential, machine, hourly price, estimate and spending limit. If you cannot find the price, say so and ask for
it. Create nothing until then.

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
Restore folder:      <path outside the edited locations>
How I roll back:     I copy touched files before each attempt, and put those
                     copies back if the attempt does not win.

Hosted option (omit if unused)
  Credential: <name only>   Machine: <type>
  Price/hour: <amount>      Estimated total: <amount>

Approve this plan? I start only after a yes.
```

## Run on a hosted machine

1. Create one resource with a recognisable name, such as `metric-loop-<date>`.
   Write its name and id in `experiment-loop.md` at once.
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
2. Stop or delete the resource whose id you wrote down. Leave every other resource
   on the account alone, also when its name looks similar.
3. Ask the client for its current list or status, and check that the resource is
   gone or stopped. A stopped machine can still bill for storage, so say so.
4. Record the final state in `experiment-loop.md`.

If step 2 or step 3 fails, tell the requester right away, before the report:

```text
WARNING: I could not confirm that <resource name, id> on <provider> is shut down.
It may still be costing money. Last known state: <state>.
Check it in the provider's console.
```
