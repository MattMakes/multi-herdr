# Build an Apple app

This guide is for the operator of a fleet run. It helps you decide if this workflow fits, start it, and answer its questions. For the phases, teammates and outputs, run `horch workflow show wf-apple-app`.

## When to use it

Use it to build an iPhone, iPad or Mac app from an empty folder, or to add a large feature to an app that exists. A large feature has its own screens, stored data or system surfaces.

Use another workflow in these cases:

- The app exists, and you add 1 small capability: `wf-new-feature`.
- The app does something wrong: `wf-bug-fix`.
- Nobody has checked yet that people want the app: `wf-product-discovery`.
- The app is a Godot game: `wf-godot-game`.

The workflow builds for 1 platform in each run. For an iPhone app and a Mac app, plan 2 runs.

## What you get

- The app, with its tests.
- The widgets, the Siri and Shortcuts actions, and the background work, when you ask for them.
- The records of the work in `docs/apple/`: flows, design, tickets, test results, accessibility fixes and the audit.
- `docs/apple/10-acceptance.md`, with the proof of each flow in the running app.
- A release archive in `build/`, and `docs/apple/09-release.md` with the metadata, the release notes and the result of each review check, when you ask for them.
- A pull request of the run.

The workflow does not upload the app, submit it for review or change your developer account.

## Before you start

**Toolchain.** You need Xcode and, for an iPhone or iPad app, a simulator of the system version that you build for. To see if horch finds Xcode, run this command:

```
horch workflow check wf-apple-app --tools
```

When Xcode is installed and the command does not find it, the active developer folder is probably that of the command line tools. Set the folder in the shell that starts the fleet:

```
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
```

**Check command.** The build needs 1 command that builds the app and runs all tests. horch finds it for a Swift package, but not for an Xcode project. Pass the command of your project with `--check`. For an empty folder, pass `sh scripts/check.sh`, and the first build ticket writes that file:

```
horch workflow plan wf-apple-app --answer platform=ios --answer store=yes --answer system_surfaces=yes --answer app_store=no --check "sh scripts/check.sh" --out ai_docs/plans/my-app/
```

Replace `my-app` with a short name for the run.

**Access.** The build and the tests need no Apple account. A signed archive needs `asc`, an App Store Connect key, and a signing identity outside your login keychain, because the sandbox of `app-release-preparer` cannot read that keychain. The README of multi-herdr tells you how to set up the key. Without them, you get an unsigned archive and a list of the steps that are left for you.

**Cost.** This is a long run. The estimate for an app with 1 list and 1 widget, with the App Store phase, is 28 sessions and 85 USD at list price, with no fix round. Each fix round adds about 7 USD. The estimate comes from the price of earlier sessions, not from a run of this workflow.

## The phases

The order puts the decisions that are expensive to change first, and the proof last.

1. **Decide (01, 02, 03).** The flows come before the design, because they name the screens, the data and the system surfaces that the design must serve. The tickets come last, when both are known.
2. **Build (04, 05).** Each ticket is 1 slice from the screen to the data, so slices can land in parallel. Widgets, intents and background work start when the slices are in, because they read the data of the app from another process.
3. **Test and repair (06, 07).** The tests come before the accessibility fixes. They protect the app while its views change. The accessibility phase also closes the defects that the tests found.
4. **Audit and prove (08, 10).** The audit of speed, logs and secrets can send work back to the build. The last review then proves each flow in the final app.
5. **Prepare the release (09).** The archive comes after phase 10, so that it holds only accepted work. For this reason, phase 09 runs after phase 10.

## Questions and gates

horch asks 4 questions before it plans:

- `platform`: `ios` covers iPhone and iPad. With `macos`, the tests and the proof run on your Mac and not on a simulator.
- `store`: say `yes` when a person expects to find their data after a restart. The design then has a data model, and the last review closes and opens the app again.
- `system_surfaces`: say `yes` for a widget, a Siri or Shortcuts action, a Live Activity or background work. With `no`, phase 05 is off.
- `app_store`: say `yes` when you want an archive and the metadata. With `no`, phase 09 is off and the run ends after the proof.

The run stops for your approval 2 times:

- **Before the build.** Read `docs/apple/02-design.md` and look at the tickets in `docs/apple/tickets/`. Check the bundle ids, the oldest system version and the data model. They are expensive to change after a release.
- **Before the archive**, when `app_store` is `yes`. Read `docs/apple/10-acceptance.md`, and start the app yourself on a device or a simulator. Say yes when the app is what you want to release.

The gates have no time limit and no default answer.

## When it goes wrong

- **`plan` says that the repository has no stack check.** Pass `--check`, as in "Before you start".
- **A teammate reports that `xcodebuild` or a simulator is absent.** Set `DEVELOPER_DIR`, or install a simulator in the settings of Xcode, under Components. Then tell the orchestrator to continue.
- **`xcodebuild` stops with `Unable to find a destination`.** Boot the simulator first, and run the same command again. This can happen when the simulator is older than the SDK of Xcode.
- **2 tickets change the Xcode project file.** horch does not run them at the same time. When this makes the build slow, ask for a first ticket that uses folders that Xcode synchronizes.
- **You do not approve the design or the tickets.** Say what must change. The build does not start, and the orchestrator queues a fix.
- **The audit or the last review asks for changes.** horch adds a fix and a new review. It stops after 3 reviews, or earlier when a round does not close findings, and asks you. Read the open lines `- [ ]` of the report before you say yes.
- **The archive has no signature.** `asc`, its key or a signing identity is absent, or the sandbox cannot read the identity. Read the list of steps in `docs/apple/09-release.md`, set up the account, and make the signed archive yourself.

## Next workflow

- `wf-release-readiness` before the first release.
- `wf-new-feature` for the next small capability.
- `wf-performance-fix` when the app is slow with real data.
- `wf-security-audit` when the app holds health data, money or passwords.
