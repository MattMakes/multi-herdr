---
name: release
description: Use when the operator types /release, or asks to ship, publish or check a new version of multi-herdr so friends get it through `horch self-update`. Releases are automatic after CI passes on main; this skill gets a release out (merges a PR with a changelog fragment, or re-runs auto-release), follows the auto-release and release workflows, fixes forward on failure, and verifies the published assets. For opening a PR, use /push-pr.
---

# /release - follow and verify an automatic release

Releases need no hand steps. When the `ci` workflow passes for a push to
`main`, `.github/workflows/auto-release.yml`:

1. Does nothing when `main` has a newer commit than the one CI tested (the CI
   run of that commit releases it), or when `changelog.d/` holds no fragment file besides `README.md`.
2. Picks the bump: patch, or minor/major when a PR merged since the last tag
   has the label `release:minor` or `release:major`.
3. Runs `scripts/release-prepare.sh`: bumps `[workspace.package] version` in
   `Cargo.toml` and `Cargo.lock`, joins the
   `changelog.d/` fragments under `## vX.Y.Z - YYYY-MM-DD` in `CHANGELOG.md`
   below the empty `## Unreleased`, and deletes the fragments.
4. Commits `Release vX.Y.Z` to `main` as github-actions[bot], tags it with
   annotated `vX.Y.Z`, and pushes both in one atomic push.
5. Calls `.github/workflows/release.yml`, which builds 5 targets and publishes
   a GitHub release with `multi-herdr-vX.Y.Z-<target>.tar.gz|.zip`,
   `SHA256SUMS`, and the changelog section as the notes.

Every `horch` older than the release then prints an update notice at boot,
and `horch self-update` installs it. A published tag must never be moved or
deleted: a friend's `horch` may already have seen it. Everything after the
tag is fix-forward.

This skill is for an operator session opened in this repository.

## 1. Get a release started

- **An open PR with a changelog fragment:** check CI is green
  (`gh pr checks <n>`), set the bump label if it should not be a patch, and
  ask the operator once: "Merge and publish? Every horch on your and your
  friends' machines will offer it." On yes,
  `gh pr merge <n> --squash --delete-branch`.
- **Entries already on `main` but no release** (an earlier run failed before
  tagging): `gh workflow run auto-release.yml --ref main`. This start does not
  look at CI, so first check that CI passed on the tip of `main`:
  `gh run list --workflow ci.yml --branch main --event push --limit 1`. When
  that run is red, fix `main` first.
- **No fragment in `changelog.d/` on `main`:** there is nothing to release.
  Say so; a change reaches users through `/push-pr` plus a fragment.

## 2. Follow the workflows

1. Take the `ci` run of the merge commit from
   `gh run list --workflow ci.yml --branch main --event push --limit 3 --json databaseId,headSha,status,conclusion,url`
   and run `gh run watch <id> --exit-status`. No release starts when it fails.
   When a newer push cancelled it, follow the run of that push.
2. `gh run list --workflow auto-release.yml --limit 3 --json databaseId,headSha,status,conclusion,url`
   and take the run that started when CI ended (retry for up to a minute while
   it registers). A skipped run belongs to a CI run that releases nothing. `gh run watch <id> --exit-status`.
3. The run summary says `Releasing vX.Y.Z (<bump>)` or that there was
   nothing to release. A notice "main moved while preparing" means a newer
   push's run will release; follow that run instead. The notice "CI passed on
   <sha>, but the tip of main is <sha>" means the same.
4. The `release` job runs `release.yml` inside the same run, so the watch
   above covers the build and publish too.

## 3. On failure

Read `gh run view <id> --log-failed` and report.

- **CI failed on `main` and auto-release was skipped:** when the only failed
  job got no runner (conclusion `cancelled`, no steps), `release-retry.yml`
  re-runs it by itself, up to 5 attempts, and the passing re-run starts
  auto-release. Any other CI failure needs a fix on `main` first.
- **Before the tag was pushed** (the `prepare` job failed): nothing reached
  users. Fix the cause on a branch through `/push-pr`. Merging it runs
  CI and then auto-release, which still sees the fragments.
- **After the tag** (the `release` job failed): `release-retry.yml` re-runs
  by itself a job that no runner took (conclusion `cancelled`, no steps), up
  to 5 attempts; follow its run with
  `gh run list --workflow release-retry.yml --limit 1`. When it gives up, or
  for another flaky runner, re-run the failed jobs
  (`gh run rerun <id> --failed`). For a broken workflow,
  merge a fix to `release.yml`, then rebuild the same tag with
  `gh workflow run release.yml -f tag=vX.Y.Z`. A publish that failed
  mid-upload leaves a draft release; a re-run deletes the draft (never the
  tag) and publishes again. A bug in horch's own code is a new release: a
  fix PR with a fragment.

## 4. Verify what was published

1. `gh release view vX.Y.Z --json url,assets`. Expect 6 assets: 5 archives
   (`aarch64-apple-darwin`, `x86_64-apple-darwin`,
   `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
   `x86_64-pc-windows-msvc`) and `SHA256SUMS`.
2. Download the archive for this machine and `SHA256SUMS` into a temp dir,
   check the digest, extract, and run `./horch --version`. It must print
   `X.Y.Z`. This is the check that a friend's `horch self-update` will work.
   The archive must also hold `complexity-sweep.tar.gz` (`.zip` in the
   Windows archive): `horch install` unpacks the complexity analyser from it.
3. `git pull --ff-only origin main` so the local checkout has the release
   commit.

## 5. Report

Give the operator: the release URL, the asset count, and the one-liner
friends run to install for the first time (from the README). Remind them
that friends already on a release just run `horch self-update`.
