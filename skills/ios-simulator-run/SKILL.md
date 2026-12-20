---
name: ios-simulator-run
description: Build, run and inspect an iOS app on a simulator through the MobileBuildMCP server (formerly XcodeBuildMCP), with xcrun simctl as the fallback. Use to run an iOS app, drive or inspect its UI, capture logs or console output, reproduce a bug or diagnose runtime behavior.
---

# iOS Simulator Run

A short playbook. Use the MobileBuildMCP tools for simulator control, UI inspection and logs. The tool names below are the bare names from MobileBuildMCP 2.7.1 (the npm package `mobilebuildmcp`, formerly `xcodebuildmcp`); your harness may show them with a server prefix, and versions rename tools. Match each step to the tool in the server's tool list that does that job. If no tool in the list does that job, use the `xcrun simctl` command given for the step, and name the missing tool in your report. If the server is not connected, use the `xcrun simctl` commands given here, and say in your report that you did.

The server must enable the `simulator` and `ui-automation` workflows (`MOBILEBUILDMCP_ENABLED_WORKFLOWS=simulator,ui-automation` in its environment, or `enabledWorkflows` in `.mobilebuildmcp/config.yaml`). Only `simulator` is on by default. It carries `snapshot_ui` and `screenshot`; `tap`, `type_text`, `gesture` and `batch` come only with `ui-automation` (true of 2.7.1). If those tools are missing, use the `xcrun simctl` fallbacks and say so in your report. `simctl` has no tap or type command: without `ui-automation`, report which UI steps you could not run.

Follow this sequence unless the task asks for a narrower action.

## 1) Get a booted simulator

- List simulators (`list_sims`, or `xcrun simctl list devices available`). Use a simulator whose state is `Booted`.
- If none is booted, boot one yourself. Prefer the device the task names, else a recent iPhone on the newest installed runtime: `boot_sim`, or `xcrun simctl boot <UDID>` then `xcrun simctl bootstatus <UDID> -b` to wait.
- Never erase or delete a simulator.

## 2) Set session defaults

Set the session defaults (`session_set_defaults`) once:
- `projectPath` or `workspacePath` (whichever the repo uses)
- `scheme` for the app
- `simulatorId` from step 1
- Optional: `configuration: "Debug"`, `useLatestOS: true`, `preferXcodebuild: true`

## 3) Build and run

- Build and run on the simulator (`build_run_sim`).
- **If the build fails**, read the error output. Fix it if it is in your task's scope, or retry once with `preferXcodebuild: true` in the session defaults. If it still fails, message the orchestrator with the first error and stop before any UI interaction.
- **After a successful build**, confirm the app launched with a UI snapshot (`snapshot_ui`) or a screenshot (`screenshot`, or `xcrun simctl io <UDID> screenshot <file>.png`).
- If the app is already built and only a launch is needed, launch it (`launch_app_sim`, or `xcrun simctl launch <UDID> <bundle id>`).
- If the bundle id is unknown, get the app path (`get_sim_app_path`), then the bundle id (`get_app_bundle_id`).

## UI interaction

- **Snapshot the UI** (`snapshot_ui`) before every tap or swipe, and again after navigation, scrolling, a sheet or any layout change. The snapshot gives each element an `elementRef`.
- **Tap** (`tap`) one `elementRef` from the latest snapshot. Use only a ref whose targets list the tap action. For several taps on the same screen with no check between them, use `batch`.
- **Type** (`type_text`) after focusing a field.
- **Gestures** (`gesture`) for scrolls and edge swipes.
- **Screenshot** (`screenshot`) for visual confirmation. Save the images you cite in your report.

## Logs and console output

- `build_run_sim` and `launch_app_sim` capture the app's runtime logs automatically and return the log file path. Read that file and summarize the important lines.
- Without the server, stream the logs: `xcrun simctl spawn <UDID> log stream --predicate 'subsystem == "<bundle id>"'`. Run it in the background with its output in a file, and stop it when you have the lines you need: by its process ID (`kill <PID>`), or with Ctrl-C if it runs in the foreground. Never stop it by name or pattern. Stop every stream you started before the report.

## Report

- Stop each log stream you started. Leave the simulator booted and the app running unless the task says to stop them; to stop the app, use `stop_app_sim` or `xcrun simctl terminate <UDID> <bundle id>`.
- The report holds: the simulator name, UDID and runtime; the scheme and bundle id; whether the build and launch succeeded; what you did in the UI, step by step; what you observed, with the paths of the screenshots and the log lines you cite; and each `simctl` fallback you used or step you could not run.

## Troubleshooting

- If the wrong app launches, confirm the scheme and bundle id.
- If an `elementRef` is stale or not tappable, take a new `snapshot_ui` after the layout settles.
- If you cannot get a simulator, a build or a launch to work, message the orchestrator with what you ran and the exact error. Do not guess at runtime behavior you did not observe.
