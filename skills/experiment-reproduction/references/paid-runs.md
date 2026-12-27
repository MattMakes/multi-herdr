# Paid runs: Modal and RunPod

Picking a cloud place is not yet permission to spend. Nothing billable may
exist until the limits below are agreed.

## Agree the limits first

Send one message with these items, then end your turn:

| Item | Content |
| --- | --- |
| Hardware | GPU type and count, memory, disk |
| Duration | Your estimate, and what it is based on |
| Cost | Current hourly price with its link, times duration, plus storage |
| Account | Modal: the account the `modal` tool is signed in to. RunPod: `RUNPOD_API_KEY`, by name only |
| Spending cap | The maximum amount you propose, for all attempts together |
| Time cap | The maximum run time you propose, for all attempts together |
| Files to send | Every file or folder that leaves the machine, with sizes |

Both caps need an explicit yes. Log them in `PROGRESS.md`. A retry uses what is
left of the same caps. If more is needed, stop the resource and ask again.

Before you send files, check the list for keys, tokens and private data, and
remove them. Third-party code gets only the files it needs, and no credentials.

Command syntax changes between versions of both tools. Read the `--help` of a
subcommand before its first use, and follow it where it differs from this file.

## Modal

Present it as the choice for short GPU jobs where each run starts clean.

1. Write `scripts/modal_run.py`:

   ```python
   import json
   import modal

   image = modal.Image.debian_slim().pip_install("<package>==<version>")
   app = modal.App("repro-<slug>", image=image)

   @app.function(gpu="<type>", timeout=<seconds>, retries=0, max_containers=1)
   def experiment(seed: int) -> dict:
       return {"seed": seed, "score": <measured value>}

   @app.local_entrypoint()
   def main(seed: int = 0):
       print(json.dumps(experiment.remote(seed)))
   ```

2. Set `timeout` so that all planned calls together stay within the time cap.
   Keep retries at zero, so that a crash does not spend money unseen.
3. Launch it, and save the output in `raw/<run-id>/`:

   ```sh
   modal run reproductions/<slug>/scripts/modal_run.py --seed 0
   ```

4. Do not deploy the app or detach the run. An attached run ends with its
   command.
5. Return results from the function. If they are too large, use a Modal volume,
   and count it as storage that may cost money.

To shut down, find the app with `modal app list` and end it with
`modal app stop <app-id>` if it is still active. List again to confirm.

## RunPod

Present it as the choice for long runs, for a remote shell, and for disk that
outlives a run.

1. Create one machine with `runpodctl`. Look up the subcommand with
   `runpodctl --help`: newer versions use `runpodctl pod create`, older ones
   `runpodctl create pod`. Set the name to `repro-<slug>`, and set the GPU,
   image and disk to the agreed values.
2. Write the machine id, start time, hourly price and stop deadline to
   `PROGRESS.md` at once, before any other work. If the session dies, this
   entry is how the machine is found again.
3. Get the connection details from the tool or the RunPod console and connect
   with `ssh`. Let `ssh` use the user's existing setup. Do not open, copy or
   print private key files.
4. Copy files with the tool's own transfer. `runpodctl send <file>` on one side
   prints a one-time code, and `runpodctl receive <code>` on the other side
   fetches the file. Send only what was agreed.
5. Start the experiment so that it survives a dropped connection, writes its
   log to disk, and ends itself at the time cap, for example with `timeout`
   inside `tmux`.
6. The end of the experiment does not end the billing. Check the run and the
   elapsed cost at intervals, and shut down before either cap is reached. Leave
   enough time to copy the results.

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
