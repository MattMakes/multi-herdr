# Failures

Find the cause in the console log and the record first. No entry here is
solved by root, by privileged mode or by a run outside Docker.

| Sign | Do this |
|---|---|
| Docker client missing, or no answer from its service | Report it with the way to install or start it. End your turn. |
| No `nvidia` runtime | Report it. Offer the same experiment on the processor, with less data or fewer steps. |
| Recorded image digest absent or different | Stop. Ask which image is right. |
| Wrong checksum in a fetch | Empty the download folder. Name the package. Start no experiment. |
| Name lookup or connection error in a run | The offline limit works. Find the address that the code wanted. Propose to fetch that file first and mount it with `--data`. The network stays off. |
| "Permission denied" in `/out` | Compare the owner of the output folder with `--user`. Correct the owner of that folder only, or use the matching number. |
| "Read-only file system" outside `/out` and `/tmp` | Use a private copy, described below. |
| Exit status 137 with no timeout | Most often the memory cap. State the current cap, and ask before you raise it. Propose a smaller batch as the other choice. |
| "No space left on device" in `/tmp` | Ask for a larger `--tmp-size`, and more memory with it. |
| "Resource temporarily unavailable" for a new process or thread | The process cap. Ask before you raise `--pids`. |
| Container name in use | Choose a new `--id`. Leave the other container as it is. |
| Time limit reached | Report a timeout, the partial results and the last log lines. Ask before a longer run. |
| Any other non-zero status | Report the status and the log lines that explain it. The run failed. |

## Code that writes next to itself

Do not mount the project writable. Put this script in `scripts/`, with the
real command and the real result folder in it, and show it in the plan:

```text
#!/bin/sh
set -eu
mkdir /tmp/work
cp -R /code/. /tmp/work/
cd /tmp/work
status=0
python train.py || status=$?
if [ -d results ]; then cp -R results /out/; fi
exit "$status"
```

Start it with `--scripts <scripts>` and `-- sh /scripts/run-copy.sh`. The copy
lives in `/tmp`, so give `--tmp-size` enough room for the code and the
results. Mount large datasets with `--data`, and do not copy them.

In an idle container, use a new folder name for each iteration and delete it
at the end of the script.
