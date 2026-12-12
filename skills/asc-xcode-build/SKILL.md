---
name: asc-xcode-build
description: Build, archive, generate export options, export, write the upload command for a human, and manage Xcode version/build numbers with the current asc xcode helpers. Use when creating an IPA or PKG for App Store Connect, TestFlight, or registered-device release testing.
---

# Xcode build and export

Use this skill when you need to build an app from source and prepare it for App Store Connect. Prefer `asc xcode archive` and `asc xcode export` over raw `xcodebuild` recipes when they fit the project.

## Preconditions

- Xcode and command line tools are installed.
- Signing identity and provisioning profiles are available, or automatic signing is enabled.
- App Store Connect auth is configured when upload or build lookup is needed.

## Fleet rule: App Store Connect writes

Local steps (version edits, `asc xcode build`, `archive`, `export` without `--wait`, `export-options generate`) change only local files; run them. Never upload, even when the assignment asks for it: a build upload (`asc builds upload`, `asc xcode export --wait`) and `asc publish` write to App Store Connect, and a human runs them. When the export succeeds, send the exact upload command to the orchestrator with `horch tell orchestrator`: the command with every value filled in, the resolved IDs, and the artifact path. In the fleet's release sandbox the upload hosts are blocked, so an upload fails anyway.

## Manage version and build numbers

```bash
asc xcode version view
asc xcode version edit --version "1.3.0" --build-number "42"
asc xcode version edit --next-build-number --app "APP_ID" --platform IOS
asc xcode version bump --type build
asc xcode version bump --type patch
asc xcode version bump --type build --next-build-number --app "APP_ID" --platform IOS
```

Use `--project-dir "./MyApp"` when not running from the project root. Use `--project "./MyApp/App.xcodeproj"` when the directory contains multiple projects. Use `--target "App"` and `--configuration "Release"` for deterministic reads and writes in multi-target or multi-configuration projects.

To avoid low build-number rejects, resolve and apply the remote-safe build number in one command:

```bash
asc xcode version edit --next-build-number --app "APP_ID" --platform IOS --output json
```

Version mutations validate the full change before writing and return structured output identifying the configurations and files changed. The editor follows recursive xcconfig includes and preserves unrelated project and xcconfig content. Use `asc builds next-build-number` separately when you only want to inspect the remote-safe value without changing the project.

Version commands read project and xcconfig settings without launching Xcode. When those settings cannot resolve the version values, the default `--xcodebuild-settings-lookup auto` falls back to `xcodebuild -showBuildSettings` and warns on stderr. Use `--xcodebuild-settings-lookup never` in automation that must not launch Xcode implicitly.

## Compile without archiving

Use `asc xcode build` for an ordinary simulator, device, or CI validation build. Provide exactly one project or workspace and a scheme.

```bash
asc xcode build \
  --project "App.xcodeproj" \
  --scheme "App" \
  --destination "platform=iOS Simulator,name=iPhone 17 Pro Max,OS=27.0" \
  --no-code-signing \
  --result-bundle-path ".asc/artifacts/App.xcresult" \
  --output json
```

When `--derived-data-path` is omitted, asc uses a stable cache outside the source checkout. In the fleet, always pass `--derived-data-path "build/DerivedData"`: the sandbox lets the agent write only inside the project, so an archive with the default cache fails (exit 65). The result-bundle destination must not already exist. Xcode logs go to stderr and the structured result goes to stdout.

## Preferred iOS/tvOS/visionOS build flow

### 1. Archive with asc

```bash
asc xcode archive \
  --workspace "App.xcworkspace" \
  --scheme "App" \
  --configuration Release \
  --clean \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --derived-data-path "build/DerivedData" \
  --xcodebuild-flag=-destination \
  --xcodebuild-flag=generic/platform=iOS \
  --output json
```

Use `--project "App.xcodeproj"` instead of `--workspace` for project-only apps.

For tvOS, pass `--xcodebuild-flag=generic/platform=tvOS` after `--xcodebuild-flag=-destination`. For visionOS, pass `--xcodebuild-flag=generic/platform=visionOS`. The export and upload steps are the same for all 3 platforms; use `--platform TV_OS` or `--platform VISION_OS` in the `--next-build-number` commands.

### 2. Export with asc

By default, `asc xcode export` generates App Store Connect export options with automatic signing. It uses a local export destination unless `--wait` is set, in which case it uses direct upload:

```bash
asc xcode export \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --ipa-path ".asc/artifacts/App.ipa" \
  --output json
```

Generate a plist separately when it needs review, reuse, or manual signing:

```bash
asc xcode export-options generate \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --output-path ".asc/ExportOptions.plist" \
  --output json
```

For manual signing, add `--signing-style manual` and optionally `--team-id "TEAM_ID"`. Existing files require `--overwrite`.

For an IPA installable on registered devices, use Xcode's current
`release-testing` method. The older `ad-hoc` spelling is deprecated by Xcode and
is not accepted by `asc`:

```bash
asc xcode export \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --ipa-path ".asc/artifacts/App.ipa" \
  --method release-testing \
  --signing-style manual \
  --team-id "TEAM_ID" \
  --output json
```

Generate the release-testing plist separately when it needs review or reuse:

```bash
asc xcode export-options generate \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --method release-testing \
  --signing-style manual \
  --team-id "TEAM_ID" \
  --output-path ".asc/ExportOptions.release-testing.plist" \
  --output json
```

`release-testing` always exports locally and cannot be combined with `--wait`.
An explicit `--export-options` plist cannot be combined with `--method`,
`--signing-style`, or `--team-id`. Device/profile reconciliation, isolated
signing, private publication, resumability, and live verification have no fleet
skill: they need a human with access to the team account. Do not assemble those
stages manually. Send `horch tell orchestrator` with the stage name, the bundle
ID, the export method, and the exact error or missing input.

Xcode can also upload directly and wait for App Store Connect processing: omit `--export-options` and add `--wait`. This is an upload. Do not run it; send it to the orchestrator for a human (see the fleet rule):

```bash
asc xcode export \
  --archive-path ".asc/artifacts/App.xcarchive" \
  --ipa-path ".asc/artifacts/App.ipa" \
  --wait \
  --output json
```

### 3. Verify the artifact

Do not send an upload command until the exported artifact passes these checks. Unpack into a folder inside the project, because the fleet sandbox writes only there:

```bash
test -s ".asc/artifacts/App.ipa"
rm -rf build/ipa-check && mkdir -p build/ipa-check
unzip -q ".asc/artifacts/App.ipa" -d build/ipa-check
plutil -p build/ipa-check/Payload/*.app/Info.plist | grep -E 'CFBundleIdentifier|CFBundleShortVersionString|CFBundleVersion'
codesign --verify --deep --strict build/ipa-check/Payload/*.app
codesign -dv --verbose=4 build/ipa-check/Payload/*.app 2>&1 | grep -E '^Authority=|^TeamIdentifier='
```

- The bundle ID, version and build number match what `asc xcode version view` reported before the archive.
- `codesign --verify` exits 0.
- The first `Authority=` line is an `Apple Distribution` certificate (or the older `iPhone Distribution`) and `TeamIdentifier` is the intended team. An `Apple Development` authority means the export used the wrong method or profile.

For a macOS `.pkg`, read the version from the archive and check the installer signature:

```bash
test -s ".asc/artifacts/MacApp.pkg"
plutil -p .asc/artifacts/MacApp.xcarchive/Products/Applications/*.app/Contents/Info.plist | grep -E 'CFBundleShortVersionString|CFBundleVersion'
pkgutil --check-signature ".asc/artifacts/MacApp.pkg"
```

The `--version` and `--build-number` of the upload command must equal these 2 values, and `pkgutil` must report a signed package from the intended team. If any check fails, report the check and its output to the orchestrator instead of the upload command.

### 4. Upload or publish

Fleet rule: the commands in this section write to App Store Connect. Never run them. Write the exact command for a human and send it to the orchestrator. See "Fleet rule: App Store Connect writes" above.

Upload an exported IPA:

```bash
asc builds upload --app "APP_ID" --ipa ".asc/artifacts/App.ipa" --wait
```

Distribute to TestFlight:

```bash
asc publish testflight --app "APP_ID" --ipa ".asc/artifacts/App.ipa" --group "GROUP_ID" --wait
```

Publish to the App Store:

```bash
asc publish appstore --app "APP_ID" --ipa ".asc/artifacts/App.ipa" --version "1.2.3" --wait
asc publish appstore --app "APP_ID" --ipa ".asc/artifacts/App.ipa" --version "1.2.3" --wait --submit --confirm
```

## macOS App Store flow

Archive with the helper:

```bash
asc xcode archive \
  --project "MacApp.xcodeproj" \
  --scheme "MacApp" \
  --configuration Release \
  --clean \
  --archive-path ".asc/artifacts/MacApp.xcarchive" \
  --derived-data-path "build/DerivedData" \
  --xcodebuild-flag=-destination \
  --xcodebuild-flag=generic/platform=macOS \
  --output json
```

If your macOS export produces a `.pkg`, export it with the helper. The upload command below is for a human; send it to the orchestrator and do not run it:

```bash
asc xcode export \
  --archive-path ".asc/artifacts/MacApp.xcarchive" \
  --pkg-path ".asc/artifacts/MacApp.pkg" \
  --output json

asc builds upload \
  --app "APP_ID" \
  --pkg ".asc/artifacts/MacApp.pkg" \
  --version "1.0.0" \
  --build-number "123" \
  --wait
```

For `.pkg` uploads, `--version` and `--build-number` are required because they are not auto-extracted like IPA metadata. Add `--export-options "ExportOptions.plist"` when the project needs a custom export configuration.

## Raw xcodebuild fallback

Use raw `xcodebuild` only when neither `asc xcode archive --help` nor
`asc xcode export --help` covers a project-specific option. Prefer passing
extra arguments through `--xcodebuild-flag` first.

```bash
xcodebuild -showBuildSettings -scheme "App"
```

## Troubleshooting

### No profiles for bundle ID during export

- Do not add `-allowProvisioningUpdates`: it can create or change provisioning profiles in the team account, and the fleet blocks it.
- Report the bundle ID and the export error to the orchestrator. A human signs into Xcode and fixes the profiles, or runs the export with `--xcodebuild-flag=-allowProvisioningUpdates`.

### CFBundleVersion too low

```bash
asc xcode version edit --next-build-number --app "APP_ID" --platform IOS
```

Then rebuild and upload again.

### Build rejected for missing macOS icon

macOS requires ICNS icons with all required sizes. Fix the asset catalog, rebuild, then export/upload again.

## Notes

- Prefer `asc xcode archive` and `asc xcode export` for deterministic local artifacts.
- The default generated export method remains `app-store-connect`; request `--method release-testing` explicitly for registered-device installs.
- Use `--overwrite` only when replacing existing local artifacts intentionally.
- Use `--wait` on upload/publish paths when the next step depends on processed builds.
- For submission readiness, use `asc-submission-health`.
