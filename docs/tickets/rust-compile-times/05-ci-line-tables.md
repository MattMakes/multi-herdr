# 05: Line-table debug info in the CI test job

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `rust-developer` · **Parallel:** yes
**Kind:** quality
**Review:** none
**Check:** `ruby -ryaml -e 'YAML.load_file(".github/workflows/ci.yml")'`
**Own:** `.github/workflows/ci.yml`

Research: `docs/research/rust-compile-times.md`, candidate C20 and proposed ticket T-D.

## Goal

The CI `test` job compiles with line-table debug info only. Panic backtraces keep file and line numbers. Compile CPU falls by about 8 %.

## Steps

1. In `.github/workflows/ci.yml`, job `test`, add a job-level block:
   ```yaml
   env:
     CARGO_PROFILE_DEV_DEBUG: line-tables-only
   ```
2. Do not change any other job. Do not change action versions or pins.
3. You cannot measure the CI gain locally. The orchestrator compares the job log of the run PR with run 47300166099 (ubuntu 91 s, macOS 132 s compile).

## Done when

The Check passes. The diff is the 2-line `env` block in the `test` job only.
