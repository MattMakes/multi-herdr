---
name: asc-cli-usage
description: Guidance for using asc cli (flags, output formats, pagination, auth, and discovery). Use when asked to run or design asc commands or interact with App Store Connect via the CLI.
---

# asc cli usage

Use this skill when you need to run or design `asc` commands for App Store Connect. `asc` is a command-line tool for App Store Connect, Apple's service where apps, builds, pricing and review are managed.

Goal: answer the question from read-only `asc` output, or propose a state-changing command with the evidence for it. Build each command from the `--help` output of the installed `asc`, not from memory or from the examples here.

## What you may run
- Run it: a command that only reads, or that changes only local files (for example `asc xcode version edit`, which changes local project files), and any command with `--dry-run`.
- Do not run it: a command that changes anything stored at Apple, with or without `--confirm`. Examples of such verbs: `create`, `edit`, `update`, `set`, `upload`, `push`, `apply`, `publish`, `submit`, `cancel`, `attach`, `delete`, `expire`, `revoke`. The list is not complete: if `--help` does not make clear that a command only reads or only changes local files, treat it as state-changing.
- Hand a state-changing command to the requester, who is whoever gave you the task (in a horch fleet: the orchestrator). A human runs it. Send 3 things:
  1. the exact command, as it would be typed
  2. the resolved IDs it uses
  3. the output that justifies it: the `--dry-run` output when `--help` lists `--dry-run`, else the read-only `view` or `list` output that shows the current state
  - Example in a horch fleet: `horch tell orchestrator "PROPOSED, not applied: asc pricing availability edit --app \"APP_ID\" --territory \"USA,GBR\" --available true. IDs: app APP_ID. Evidence: <output of asc pricing availability view --app \"APP_ID\">"`
  - With nobody to send it to, put the same 3 things in your result.
- Done when: the question is answered from read-only output, or the proposal is sent. Say in your result that the change is proposed, not applied. Do not wait for the human to run it.
- A question about the task goes to the requester once, with your recommendation. With nobody to ask, record the question in your result and continue.

## Command discovery
- Always use `--help` to discover commands and flags.
  - `asc --help`
  - `asc builds --help`
  - `asc builds list --help`
- Use `asc search` for local, deterministic command discovery when you know the workflow but not the command path.
  - `asc search "submit app for review"`
  - `asc search --output table "upload build"`
- Use `asc schema` to inspect bundled App Store Connect endpoint schemas and request/query fields before designing API-facing commands.
  - `asc schema --pretty "GET /v1/apps"`
  - `asc schema --method POST appStoreVersions`
- Use `asc capabilities` first to learn whether the CLI can do a task at all. A workflow that it lists under the status `web-session` or `not-public-api` is not fully done by a normal `asc` command: report that to the requester instead of searching for a command.
  - `asc capabilities --area release --output table`
  - `asc capabilities --status web-session --output table`
  - `asc capabilities --status not-public-api --output markdown`

## Verbs
Use the verb that `--help` of the installed `asc` shows as primary, not an alias it marks as deprecated. The commands below are examples of that rule; the `edit` and `create` ones are propose only.
- Read with `view`, not the older `get` alias.
  - `asc apps view --id "APP_ID"`
  - `asc versions view --version-id "VERSION_ID"`
  - `asc pricing availability view --app "APP_ID"`
- Update with `edit`.
  - `asc pricing availability edit --app "APP_ID" --territory "USA,GBR" --available true`
  - `asc app-setup availability edit --app "APP_ID" --territory "USA,GBR" --available true`
  - `asc xcode version edit --build-number "42"`
- Availability `edit` only updates: an app with no availability yet needs `asc pricing availability create` first. When you propose `create`, say in the proposal that Apple can reject this first-time setup through its API; a human then configures Pricing and Availability on the App Store Connect web site.
  - `asc pricing availability create --app "APP_ID" --territory "USA,GBR" --available true --available-in-new-territories true`
- Use `set` only where `--help` shows `set` as the primary verb.

## Flag conventions
- Use explicit long flags (e.g., `--app`, `--output`). Some newer commands prompt for a missing field when run interactively, so pass every field as a flag.
- Destructive operations require `--confirm`. You never pass it: see "What you may run".
- Use `--paginate` when the task needs all pages, for example to resolve an ID or to state that something does not exist. One page is not proof.

## Output formats
- Output defaults are TTY-aware: `table` in interactive terminals, `json` when piped or non-interactive.
- Read JSON for anything you parse. Use `--output table` or `--output markdown` only for text you paste into a result.
- `--pretty` is only valid with JSON output.

## Authentication and defaults
- `asc` reads credentials from the keychain (stored by `asc auth login`), else from the env vars `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_PRIVATE_KEY_PATH`, `ASC_PRIVATE_KEY`, `ASC_PRIVATE_KEY_B64`.
- Check first: run the first read-only command of your task (for example `asc apps view --id "APP_ID"`). Output without an auth error proves that auth works.
- When it fails with an auth error, or `asc` is not found: do not run `asc auth login` and do not set keys yourself. Retry once, then report the exact command and error to the requester and stop.
- Never print or send the value of `ASC_PRIVATE_KEY` or `ASC_PRIVATE_KEY_B64`, or the content of the file at `ASC_PRIVATE_KEY_PATH`.
- `ASC_APP_ID` can provide a default app ID.

## Timeouts
- `ASC_TIMEOUT` / `ASC_TIMEOUT_SECONDS` control request timeouts.
- `ASC_UPLOAD_TIMEOUT` / `ASC_UPLOAD_TIMEOUT_SECONDS` control upload timeouts.
