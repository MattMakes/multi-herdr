---
name: asc-crash-triage
description: Triage TestFlight crashes, beta feedback, and performance diagnostics using asc. Use when the user asks about TF crashes, TestFlight crash reports, beta tester feedback, app hangs, disk writes, launch diagnostics, or wants a crash summary for a build or app.
---

# asc crash triage

Goal: tell the requester what is crashing, hanging or drawing complaints in a TestFlight app, on which builds and devices, and since when, from data you checked is complete.

`asc` is the command-line client for App Store Connect, Apple's service that holds TestFlight (TF, beta test) crash reports, tester feedback and performance diagnostics. If `asc` is not on PATH, stop and report it. Setup and flags are in the `asc-cli-usage` skill.

"Report" and "ask" mean: to whoever gave you the task. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

A signature is a group of crashes or diagnostics with the same cause. Weight is the value the diagnostics list reports for each signature.

Done when:

- every fetch exited 0 with no `errors` array, or its failure is reported in place of a summary
- the summary names the data kinds fetched, the filters used (app, build, device, OS) and whether the set is full or "newest N only"
- every count and ranking in the summary comes from the fetched records
- the summary closes with the 1-3 issues to look at first

## Workflow

1. Check auth: `asc auth status --validate`. If it fails, stop and report that auth is not configured (`asc auth login` or the `ASC_*` variables in `asc-cli-usage`).
2. Resolve the app ID if not provided (use `asc apps list`, or the `asc-id-resolver` skill when the name is ambiguous).
3. Fetch the data kind the request names. Pass `--output json` when you parse the result.
   - crash, crash report: crashes list
   - tester feedback, comments, screenshots: feedback list
   - hang, disk write, slow launch: performance diagnostics (needs a build ID)
   - a general "how is this build doing": crashes first, then diagnostics. Say which you ran.
   - A summary needs the full set for the build or app: use `--paginate`, with `--build-id` when the request names a build. Use `--limit 10` only when the request says "recent" or "latest", and then label the count, the ranking and the timeline "newest 10 only".
4. Verify the data (see "Verify before you summarize").
5. Read the result (see "Read the result").
6. Present a human-readable summary (see "Summary format").

The commands below are examples of one goal: list crashes, feedback or diagnostics for one app, filtered by build, newest first, as JSON. If `asc` rejects a subcommand or flag as unknown, run `asc <command> --help`, use the current equivalent and note the change in your report. Stop only when no equivalent exists.

When blocked: a missing `asc` or failed auth stops the job at once. Run any other failing command (a failure as "Verify before you summarize" defines it) once more. On the second failure stop and report as that section says, plus which data kinds you did fetch.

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

Requires a build ID (see "Resolving IDs").

- List diagnostic signatures: `asc performance diagnostics list --build-id "BUILD_ID"`
- Filter by type: `asc performance diagnostics list --build-id "BUILD_ID" --diagnostic-type "HANGS"`
  - Types: `HANGS`, `DISK_WRITES`, `LAUNCHES`
- View logs for a signature: `asc performance diagnostics view --id "SIGNATURE_ID"`
- Download all metrics: `asc performance download --build-id "BUILD_ID" --output /tmp/metrics.json`. Here `--output` is a file path, not a format. Write the file outside the repository and delete it when done, unless the request asks for the file.

## Resolving IDs

For anything beyond these basic lookups (pre-release versions, TestFlight groups and testers, ambiguous names), use the `asc-id-resolver` skill.

- App ID from name: `asc apps list --name "AppName"` or `asc apps list --bundle-id "com.example.app"`
- Latest build ID: `asc builds info --app "APP_ID" --latest --platform IOS`. Use `--platform MAC_OS`, `TV_OS` or `VISION_OS` for an app on that platform.
- Recent builds: `asc builds list --app "APP_ID" --sort -uploadedDate --limit 5`
- Set default: `export ASC_APP_ID="APP_ID"`

## Read the result

This skill does not pin the JSON field names: read them from the data.

1. Print one record with `--output json --pretty` and find the fields that hold the exception type or crash reason, the build, the device model, the OS version and the date. Check: you can name each field, or you state which one is absent.
2. Group crashes on the exception type or crash reason field. If the list carries none, look in `asc testflight crashes --help` for a subcommand that shows one crash or its log, and use it to read the reason of each record, or of the newest ones when the set is large (say how many). If there is none, group by build + device + OS and say so in the summary.
3. Rank groups by count. Rank diagnostic signatures by weight, largest first, per type.

## Summary format

For a crash summary these five headings are the minimum, ranked by count:

1. **Total count**: how many crashes in the result set.
2. **Top crash signatures**: grouped by exception type or crash reason, ranked by count.
3. **Affected builds**: which build versions are impacted.
4. **Device & OS breakdown**: most affected device models and OS versions.
5. **Timeline**: when crashes started or spiked.

For feedback: give the count, group the comments into themes, quote 1-2 representative comments per theme, and name the matching crash signature where one exists.

For performance diagnostics: the highest-weight signatures first, per type.

Close with the 1-3 issues to look at first and why. You decide the themes, the order within the rules above and which issues come first. Shape the rest of the summary to the question asked.

## Notes

- Default output is TTY-aware: `table` in an interactive terminal, `json` when piped or non-interactive. Use `--output table` or `--output markdown` for quick human review.
- Use `--pretty` with JSON for debugging command output.
