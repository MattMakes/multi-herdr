# A release waits out a missing macOS runner

GitHub cancels a job after about 15 minutes when no hosted runner takes it,
and the run ends with the conclusion `failure`. The `macos-15` runners are
often short. The releases v0.7.14 and v0.7.17 stopped after the tag for this
reason: each of the 2 macOS targets had its own job, a job got no runner, and
the job `publish` did not run. `release.yml` now builds both macOS targets in
1 job, so a release needs 1 macOS runner. `.github/workflows/release-retry.yml`
starts when a run of `auto-release` or `release` fails, and
`scripts/release-retry.sh` re-runs the failed jobs while the failure is a job
that no runner took, up to 5 attempts in all.

A build of the macOS targets on a Linux runner would need no macOS runner. It
was not chosen: `horch` links `CoreFoundation`, so the build would need a copy
of the Apple SDK in CI.

## Consequences

- A job that no runner took has the conclusion `cancelled` and the runner id 0.
  Any other failure is not re-run: a broken build fails once
- A run that the operator cancels has the conclusion `cancelled`, so nothing
  re-runs it
- The retry job waits for each attempt, up to 150 minutes. After the last
  attempt it fails and names the command that starts the run again
- `workflow_run` runs only the version of `release-retry.yml` on the default
  branch
- The 2 macOS targets build one after the other, so that job takes about twice
  as long as before
- The upload of a build job is `archive-<matrix name>` and can hold more than 1
  archive. `publish` reads every `archive-*`
