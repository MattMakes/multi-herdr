# Paid runs: Modal and RunPod

The default place is a local container. Use a paid service only when the user
wants it, and only behind the gate below.

## The paid gate

Stop here before any command that creates, starts, restarts or resizes a paid
resource. That covers `modal run`, `modal deploy`, `modal volume create`,
`runpodctl pod create`, `runpodctl pod start`, `runpodctl pod restart`,
`runpodctl pod update` and `runpodctl network-volume create`. Choosing a cloud
place, or a plan that names one, is not yet permission to spend.

Send one message with these items:

| Item | Content |
| --- | --- |
| Command | The exact command that starts the cost |
| Hardware | GPU type and count, memory, disk |
| Duration | Your estimate, and what it is based on |
| Expected cost | Current hourly price with its source, times duration, plus storage |
| Stop command | The exact command that ends the cost, from the section of the service below |
| Account | Modal: the account the `modal` tool is signed in to. RunPod: the variable or settings file with the key, by name only |
| Spending cap | The maximum amount you propose, for all attempts together |
| Time cap | The maximum run time you propose, for all attempts together |
| Files to send | Every file or folder that leaves the machine, with sizes |

These commands print prices and start nothing: `modal billing rates` and
`runpodctl gpu list`.

Run nothing that costs money until the user answers with a yes that covers the
expected cost and both caps. Go on with work that needs no paid resource. No
reply counts as a no. Log the yes and the caps in `PROGRESS.md`. A retry uses
what is left of the same caps. If you need more, or other hardware, stop the
resource and pass the gate again.

Before you send files, check the list for keys, tokens and private data, and
remove them. Third-party code gets only the files it needs, and no credentials.

Command syntax changes between versions of both tools. Read the `--help` of a
subcommand before its first use, and follow it where it differs from this file.

## Modal

Present it as the choice for short GPU jobs where each run starts clean.

1. Make a lock for Linux on x86-64 and the Python version of the image, as in
   "Install packages from a lock" of `places.md`. Its packages are part of the
   gate message, because Modal builds the image when the run starts.
2. Write `scripts/modal_run.py`:

   ```python
   import json
   import modal

   image = modal.Image.debian_slim(python_version="<exact version>").pip_install_from_requirements(
       "<target folder>/env/requirements.lock.txt",
       extra_options="--require-hashes --only-binary=:all:",
   )
   app = modal.App("repro-<target>", image=image)

   @app.function(
       gpu="<type>",
       timeout=<seconds>,
       startup_timeout=<seconds>,
       retries=0,
       max_containers=1,
   )
   def experiment(seed: int) -> dict:
       return {"seed": seed, "score": <measured value>}

   @app.local_entrypoint()
   def main(seed: int = 0):
       print(json.dumps(experiment.remote(seed)))
   ```

3. `timeout` limits 1 call and `startup_timeout` limits the start before it. Set
   both so that all planned calls together stay within the time cap. Keep
   retries at zero, so that a crash does not spend money unseen.
4. After the yes, launch it, and save the output in `raw/<run-id>/`:

   ```sh
   modal run <target folder>/scripts/modal_run.py --seed 0
   ```

5. Do not deploy the app, and do not use `--detach`. An attached run ends with
   its command.
6. Return results from the function. If they are too large, use a Modal volume,
   and count it as storage that may cost money.

To shut down, find the app with `modal app list`. If it is still active, end it:

```sh
modal app stop <app-id> --yes
```

Without `--yes` the command waits for a confirmation. Use only the id of the app
that you started. List again to confirm.

## RunPod

Present it as the choice for long runs, for a remote shell, and for disk that
outlives a run.

1. After the yes, create one machine with the agreed values:

   ```sh
   runpodctl pod create --name repro-<target> --image <image>:<exact tag> --gpu-id "<GPU id>" --gpu-count <n> --container-disk-in-gb <n> --volume-in-gb <n>
   ```

   Pass no key with `--env`. The older form `runpodctl create pod` is
   deprecated. If the installed tool knows only that form, ask the user to
   update it.
2. Write the machine id, start time, hourly price and stop deadline to
   `PROGRESS.md` at once, before any other work. If the session dies, this
   entry is how the machine is found again.
3. `runpodctl ssh info <pod-id>` prints the `ssh` command for the machine. Use
   that command. Do not open, copy or print private key files.
4. Copy files with the tool's own transfer. `runpodctl send <file>` on one side
   prints a one-time code, and `runpodctl receive <code>` on the other side
   fetches the file. Send only what was agreed.
5. Start the experiment so that it survives a dropped connection, writes its
   log to disk, and ends itself at the time cap, for example with `timeout`
   inside `tmux`.
6. The end of the experiment does not end the billing. Check the run and the
   elapsed cost at intervals, and shut down before either cap is reached. Leave
   enough time to copy the results.

To shut down, stop the machine, then read its state:

```sh
runpodctl pod stop <pod-id>
runpodctl pod get <pod-id>
```

`runtimeStatus` in the answer shows whether it still runs. A stopped machine
keeps its volume disk, and that disk still costs money. Only
`runpodctl pod delete <pod-id>` ends all cost. It destroys the disk, so ask
first. Afterwards `runpodctl pod get <pod-id>` must report that the machine is
not found.

## Shutdown

Do this when the run finishes, crashes, is interrupted or gets to a cap. Do it
before you analyse results or debug.

1. **Save.** Copy logs, partial output and results to `raw/<run-id>/`. If the
   copy fails or would go past a cap, continue with the next step and report
   what was lost.
2. **Stop.** Stop the Modal app or the RunPod machine.
3. **Confirm.** Ask the service for the state of that id. A stop command that
   returned without an error is not proof.
4. **Check storage.** Look for volumes and stopped machine disks. Tell the user
   what still costs money, and how much if the service shows it. Deleting
   storage destroys data, so ask before you do it.
5. **Log.** Record the outcome, the confirmed state, elapsed time and estimated
   cost. A crash is logged as a failed attempt.

Example: the caps are 6 hours and 15 US dollars, and the run dies at the 2 hour
mark. Copy the partial log, stop the machine, see the stopped state in the
service's answer, and log the failed attempt. Then report. The remaining 4
hours are not a reason to leave the machine on while you investigate.

**If you cannot confirm the stop,** send a message immediately, before any
other work. Give the service, the resource name and id, the last known state
and the hourly price. Explain the manual route: the machine's page in the
RunPod console or the app's page in the Modal dashboard, and the matching stop
command. Keep the matter open in `PROGRESS.md` until the state is confirmed.

Never finish your task while a paid resource is running without saying so.
