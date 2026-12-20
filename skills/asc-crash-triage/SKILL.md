---
name: asc-crash-triage
description: Triage TestFlight crashes, beta feedback, and performance diagnostics using asc. Use when the user asks about TF crashes, TestFlight crash reports, beta tester feedback, app hangs, disk writes, launch diagnostics, or wants a crash summary for a build or app.
---

# asc crash triage

Use this skill to fetch, analyze, and summarize TestFlight crash reports, beta feedback, and performance diagnostics.

## Workflow

1. Check auth: `asc auth status --validate`. If it fails, stop and report that auth is not configured (`asc auth login` or the `ASC_*` variables in `asc-cli-usage`).
2. Resolve the app ID if not provided (use `asc apps list`, or the `asc-id-resolver` skill when the name is ambiguous).
3. Fetch data with the appropriate command. Pass `--output json` when you parse the result.
4. Verify the data (see "Verify before you summarize").
5. Parse JSON output and present a human-readable summary.

## Verify before you summarize

- A command that exits non-zero, or JSON that holds an `errors` array, is a failure. Report the command and the error. Do not summarize partial data.
- An empty `data` array is a result, not an error. Report "0 crashes" (or feedback, or signatures) for the filter you used, and say that App Store Connect crash data can be 24-48h behind.
- If the number of records equals `--limit`, the list is truncated. Run the command again with `--paginate` before you report a Total count, or label the count "at least N (newest N only)".
- Check that each record's build matches the `--build-id` filter you asked for before you name affected builds.

## TestFlight crash reports

List recent crashes (newest first):

- `asc testflight crashes list --app "APP_ID" --sort -createdDate --limit 10`
- Filter by build: `asc testflight crashes list --app "APP_ID" --build-id "BUILD_ID" --sort -createdDate --limit 10`
- Filter by device/OS: `asc testflight crashes list --app "APP_ID" --device-model "iPhone16,2" --os-version "18.0"`
- All crashes: `asc testflight crashes list --app "APP_ID" --paginate`
- Table view: `asc testflight crashes list --app "APP_ID" --sort -createdDate --limit 10 --output table`

## TestFlight beta feedback

List recent feedback (newest first):

- `asc testflight feedback list --app "APP_ID" --sort -createdDate --limit 10`
- With screenshots: `asc testflight feedback list --app "APP_ID" --sort -createdDate --limit 10 --include-screenshots`
- Filter by build: `asc testflight feedback list --app "APP_ID" --build-id "BUILD_ID" --sort -createdDate`
- All feedback: `asc testflight feedback list --app "APP_ID" --paginate`

## Performance diagnostics (hangs, disk writes, launches)

Requires a build ID. Resolve via `asc builds info --app "APP_ID" --latest --platform IOS` (or `MAC_OS`, `TV_OS`, `VISION_OS`) or `asc builds list --app "APP_ID" --sort -uploadedDate --limit 5`.

- List diagnostic signatures: `asc performance diagnostics list --build-id "BUILD_ID"`
- Filter by type: `asc performance diagnostics list --build-id "BUILD_ID" --diagnostic-type "HANGS"`
  - Types: `HANGS`, `DISK_WRITES`, `LAUNCHES`
- View logs for a signature: `asc performance diagnostics view --id "SIGNATURE_ID"`
- Download all metrics: `asc performance download --build-id "BUILD_ID" --output ./metrics.json`

## Resolving IDs

For anything beyond these basic lookups (pre-release versions, TestFlight groups and testers, ambiguous names), use the `asc-id-resolver` skill.

- App ID from name: `asc apps list --name "AppName"` or `asc apps list --bundle-id "com.example.app"`
- Latest build ID: `asc builds info --app "APP_ID" --latest --platform IOS`. Use `--platform MAC_OS`, `TV_OS` or `VISION_OS` for an app on that platform.
- Recent builds: `asc builds list --app "APP_ID" --sort -uploadedDate --limit 5`
- Set default: `export ASC_APP_ID="APP_ID"`

## Summary format

When presenting results, organize by severity and frequency:

1. **Total count** — how many crashes/feedbacks in the result set.
2. **Top crash signatures** — group by exception type or crash reason, ranked by count.
3. **Affected builds** — which build versions are impacted.
4. **Device & OS breakdown** — most affected device models and OS versions.
5. **Timeline** — when crashes started or spiked.

For performance diagnostics, highlight the highest-weight signatures first.

## Notes

- Default output is TTY-aware: `table` in an interactive terminal, `json` when piped or non-interactive. Pass `--output json` to parse, and `--output table` or `--output markdown` for quick human review.
- Use `--paginate` to fetch all pages when doing a full analysis.
- Use `--pretty` with JSON for debugging command output.
- Crash data from App Store Connect may have 24-48h delay.
