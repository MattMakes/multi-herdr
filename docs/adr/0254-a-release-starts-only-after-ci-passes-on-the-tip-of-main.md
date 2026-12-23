# A release starts only after CI passes on the tip of main

`.github/workflows/auto-release.yml` starts when the `ci` workflow completes
on `main` (`workflow_run`), and not on the push. Both workflows used to start
on the same push, so a release could go out while CI was red. The job
`prepare` runs only when the CI run has the conclusion `success`, the event
`push` and the head branch `main`. It then compares the commit that CI tested
with the tip of `main`, and releases nothing when they differ: the CI run of
the newer push starts its own release.

A required check in the ruleset of `main` would not work. The workflow pushes
the release commit to `main` with `GITHUB_TOKEN`, no CI runs on that commit,
and the rule would block the push.

## Consequences

- The event check is a security limit. The `branches` filter of `workflow_run`
  matches the name of the head branch, so the CI run of a pull request from a
  fork whose branch is named `main` passes the filter. The triggered workflow
  has a write token.
- The concurrency group has the same condition as the job. GitHub keeps only 1
  waiting run in a group, so a run that will skip its job could otherwise
  replace a waiting release.
- `workflow_run` runs only the version of the file on the default branch. A
  change to the trigger has its first real test after the merge.
- `ci.yml` cancels the CI of an older push. That run does not have the
  conclusion `success`, and the newer push releases the changes of both.
- A red CI run on `main` holds every release until a fix lands. This includes
  the job `deny`, which can fail with no change in the repository when a new
  advisory names a dependency. `deny.toml` holds the exceptions, each with its
  reason.
- `workflow_dispatch` starts a release without a look at CI. It is the manual
  way out, so check CI on the tip of `main` first.
- `rust-toolchain.toml` names the Rust version, and the 3 workflows repeat it,
  so CI tests the compiler that builds the release. A new Rust release cannot
  turn CI red, and hold a release, on its own. Dependabot changes only
  `rust-toolchain.toml`. A step of the CI job `scripts` then fails until the
  workflows have the same version.
- Dependabot waits 7 days before it offers a new version, the period of
  [ADR 0030](0030-agent-cli-updates-wait-out-a-7-day-release-cooldown.md). The
  wait does not apply to its security updates.
