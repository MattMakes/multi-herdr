# Pass Checklists

Run the three passes yourself, one after another: A, then B, then C. A `{NAME}` below stands for a project fact that you collected from the table "Project facts to collect" at the end of this file; you do not write out a filled copy of a checklist.

One home for each shared rule, all in `SKILL.md`: the per-finding template (Step 5; pass findings use a plain `### <short title>`, and Step 5 adds the `N.M` number), when a pass is complete (Step 3), grouping by root cause (Operating rules) and severity (Severity guide).

Each task below states what to find first. Its list is a set of examples, most of them from one camera and photo app: use the ones that fit this app, add the ones its own frameworks and domain need, and write "not applicable" in the pass file for a task that has no subject here. An API named in an example is not dated here: before you cite one as a replacement, check it against the project's deployment target in the SDK documentation or in the deprecation message of the compiler.

---

## Pass A — Concurrency & API modernity

Scope: **Swift concurrency** and **API modernity** in the app at {PROJECT_PATH}.

Do not propose code; point at problems.

EXCLUDE these directories: {EXCLUDED_DIRS}

Project context:
- Deployment targets: iOS {IOS_TARGET}, macOS {MACOS_TARGET}, whichever the project has.
- The compiler warnings of Step 2 (canonical input for the concurrency audit): {BUILD_WARNINGS}

Your tasks:

1. **Trace each compiler warning** to its surrounding code and explain root cause. Propose architectural fixes (mark a class `@MainActor`, make it an actor, introduce a Sendable snapshot type) — not code changes.

2. **Find concurrency anti-patterns the compiler may have missed**: work that hops threads or actors by hand where the language can check it. Examples:
   - `DispatchQueue.main.async` inside async functions (should be `await MainActor.run` or `@MainActor` annotation)
   - `Task.detached` uses without cancellation handling
   - Completion-handler APIs (for example PhotoKit, AVFoundation, URLSession) where async equivalents exist
   - `withCheckedContinuation` wrappers that could be replaced by direct async overloads
   - `dispatchQueue.sync` / `.async` patterns that should be actors
   - `nonisolated(unsafe)` usages
   - Singletons accessed across actor boundaries

3. **Find older APIs that have a replacement at the deployment target.** For each Apple framework the app imports, start from the deprecation warnings of the compiler, then look for availability guards below the deployment target. Examples:
   - PhotoKit / AVFoundation completion-handler methods with async variants
   - AVCaptureDevice.RotationCoordinator instead of orientation enums
   - `@Observable` migration completeness (any lingering `ObservableObject` / `@Published`)
   - URLSession async-await
   - `UIApplication.shared.connectedScenes` instead of `.windows`
   - Any `@available(iOS X.0, *)` or `@available(macOS X.0, *)` guards where X is now below the deployment target

4. **Read these hot-spot files carefully** (not just grep):
{HOT_SPOT_FILES}

5. **Record findings**, one per root cause, in `pass-a.md`.

---

## Pass B — Dead code, duplication, refactor candidates

Scope: **dead code, duplicated code, and refactor candidates** in the app at {PROJECT_PATH}.

EXCLUDE these directories: {EXCLUDED_DIRS}

Project context:
- ~{LOC} LOC across {FILE_COUNT} Swift files.
- Known suspected stale files (verify and flag): {KNOWN_STALE_FILES}
- Known duplicated helpers (use as model for finding others): {KNOWN_DUPLICATES}

Your tasks:

1. **Find `#if false` blocks and commented-out alternates.** Use grep to locate `#if false` regions and contiguous `//`-commented Swift code blocks. For each: file:line, intent guess (obsolete vs intentional A/B), recommendation (delete, or file an issue or ADR; never leave it with a TODO).

2. **Find helpers that appear in 2 or more files.** Start with the kinds of helper that this app's domain needs most. Examples:
   - Image encode/decode helpers (CIImage → JPEG/PNG, UIImage decode/orientation)
   - Thumbnail creation
   - Orientation conversion (CGImagePropertyOrientation ↔ UIImage.Orientation)
   - Palette / model serialization
   - File-path / Documents-dir construction
   - JSON encode/decode wrappers
   - Photo library album lookup / creation
   - Anything else appearing verbatim in 2+ files

3. **Find files with poor cohesion or depth.** Flag a file that mixes jobs that change for different reasons, a module whose interface is as wide as its work, or a file that the project's own complexity analyzer or linter flags (the project docs or its CI configuration name it; with none, skip this test). A line count is not the test. For each, propose a sensible split (e.g., "extract delegate methods into `Foo+AVCaptureDelegate.swift`").

4. **Find TODO/FIXME/HACK/XXX/`#warning` markers.** Each with file:line and a one-line summary of what's pending.

5. **Find stale files / unused code**:
   - Files with `_OLD`, `Old_`, `_v1`/`_v2`, `Legacy`, `Deprecated` in their names
   - Files where most/all content is `#if false`'d
   - Types/methods that aren't referenced anywhere (quick xref via grep)
   - Filename typos (e.g., `Extensinos.swift` instead of `Extensions.swift`)

6. **Find naming / organization inconsistencies.** Spelling mistakes in symbol names, files in the wrong folder, mixed file-organization conventions.

7. **Find `print()` calls** not behind `#if DEBUG`. Group by file with counts; flag any that wrap sensitive data.

8. **Find ad-hoc magic constants** that should be named (image dimensions, JPEG quality, retry counts, hardcoded URL strings, album names).

9. **Record findings** in `pass-b.md`.

---

## Pass C — Bugs, logic errors, security, performance

Scope: **bugs, logic errors, security, performance and SwiftUI quality** in the app at {PROJECT_PATH}.

EXCLUDE these directories: {EXCLUDED_DIRS}

Project context:
- App type: {APP_TYPE} (e.g., camera app with dithering, productivity app, etc.)
- Targets: {TARGET_LIST}
- API: {API_LAYER_DESCRIPTION} (e.g., tRPC client talking to dev/prod endpoints)
- IAP: {IAP_DESCRIPTION} (e.g., StoreKit 2 / RevenueCat)
- Subsystems the task flags for extra scrutiny: {FLAGGED_SUBSYSTEMS}

Your tasks:

1. **Bugs and logic errors.** Read these hot-spot files closely (not just grep):

{HOT_SPOT_FILES}

   Look for code that can crash, lose data or reach a wrong state on an input or a timing that the author did not expect. Examples:
   - **Force-unwraps (`!`)** on optionals — especially in init paths, `UIImage(data:)!`, `URL(string:)!`, `Bundle.main.url(forResource:)!`
   - **Force-try (`try!`)** and **force-cast (`as!`)**, particularly in static initializers
   - **`fatalError`** in non-debug code paths
   - **Unchecked array indexing** (e.g., `arr[0]`, `palette[i]` without bounds checks)
   - **Error-eating `catch { }`** blocks
   - **Missing permission handling**: states of a system permission that the code never handles (for Photos: `.limited`, `.denied`, `.notDetermined`)
   - **Retain cycles** in closures (`[weak self]` missing where it should be)
   - **Race conditions** — work that should be on main but isn't (or vice versa); fetch-after-create races
   - **Async cancellation** — long-running Tasks that should be cancellable
   - **Format / UTI mismatches** where the app reads or writes media (for example PhotoKit content editing)
   - **State-init paths** — `@State` declared on passed values (silently ignores updates)

2. **Security:** find where a secret, a credential or user data can leave its intended place. Examples:
   - Hardcoded secrets, API keys, tokens — grep for `Bearer`, `apiKey`, `secret`, `Authorization`, base64 blobs
   - Auth-token storage (Keychain vs UserDefaults vs in-memory)
   - Debug vs prod URL switching mechanism — is it gated by `#if DEBUG` only? (dangerous — release builds can ship to dev)
   - User data written to disk — sane location (Documents vs Caches vs Application Support)?
   - Debug log / zip exports — verify they don't include PII, device IDs, IAP receipts
   - Entitlements files per target

3. **Performance:** find work that is repeated per frame, per keystroke or per `body` evaluation and could be done once, and blocking work on the main thread. Examples:
   - **Per-frame allocations** in render pipelines (Metal/CoreImage filters that allocate buffers per `outputImage` call)
   - **`CIContext` lifecycle** — fresh `CIContext()` per render is expensive
   - **Repeated JPEG/PNG re-encoding** during slider drags / live editing
   - **Full image decode for metadata only** (`UIImage(data:)` to extract orientation when `CGImageSource` is cheaper)
   - **Synchronous PhotoKit / large-collection fetches** on main thread
   - **AVCapture session reconfiguration churn** on parameter changes
   - **Heavy work in SwiftUI view body** (formatters, sorts, decodes that should be hoisted out of `body`)

4. **SwiftUI / UI** (if SwiftUI is in use; findings go to report §8). Read the main view files and shared UI helpers:
   - `@State` / `@Bindable` / `@Observable` misuse
   - Modifier ordering bugs
   - Missing accessibility labels, Dynamic Type or dark-mode gaps
   - Missing `Equatable` on hot leaf views

5. **Record findings** in `pass-c.md`.

---

## Project facts to collect

Collect these once, before Pass A, and add them to `scope.md`. A fact marked optional may stay empty.

| Fact | How to get it |
|---|---|
| `{PROJECT_PATH}` | Current working directory. |
| `{EXCLUDED_DIRS}` | The excluded directories of Step 1, plus dependency and build folders such as `Pods/` and `.build/`. |
| `{IOS_TARGET}` / `{MACOS_TARGET}` | `grep -h "IPHONEOS_DEPLOYMENT_TARGET\|MACOSX_DEPLOYMENT_TARGET" *.xcodeproj/project.pbxproj \| sort -u`. For a Swift package with no Xcode project, read the platforms that `Package.swift` declares. |
| `{BUILD_WARNINGS}` | `warnings.md` of Step 2. Empty when the build failed. |
| `{LOC}` / `{FILE_COUNT}` | The counts of Step 1. |
| `{KNOWN_STALE_FILES}` | `find . -name '*OLD*' -o -name '*_OLD*' -o -name 'Old_*'` plus a quick grep for `#if false` at file top. |
| `{KNOWN_DUPLICATES}` | Optional: leave blank on first run. If the codebase was audited before, seed Pass B with known dup paths. |
| `{HOT_SPOT_FILES}` | The 10 hot-spot files of Step 1, plus any central state files named in the project docs. |
| `{APP_TYPE}` / `{TARGET_LIST}` / `{API_LAYER_DESCRIPTION}` / `{IAP_DESCRIPTION}` | Read the project's agent docs and README. API and IAP are optional: write "none" when the app has no network layer or no in-app purchase. |
| `{FLAGGED_SUBSYSTEMS}` | Optional. Whatever the task names for extra scrutiny. |
