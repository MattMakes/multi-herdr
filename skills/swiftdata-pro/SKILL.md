---
name: swiftdata-pro
description: Writes, reviews, and improves SwiftData code using modern APIs and best practices. Use when reading, writing, or reviewing projects that use SwiftData.
metadata:
  version: "1.0"
---

Goal: SwiftData code that avoids the known crashes, data-loss traps and unsupported APIs in the reference files, uses modern APIs, and follows the project's conventions.

Report only genuine problems - do not nitpick or invent issues. A genuine problem is code that a reference file says will not build, crashes, loses data, is quietly ignored or behaves incorrectly. `references/core-rules.md` sorts its rules into "always a finding", "a finding only when the code shows the cost" and "background facts".

Versions: use a feature only when the project's minimum deployment target supports it. Read that target and the Swift version from the project (its build settings or `Package.swift`), and never raise either to fit a rule. The version numbers below are the releases this skill knows, up to iOS 26 and Swift 6.2. "iOS 18+" and "iOS 26+" include the coordinated release of another Apple platform, such as macOS 26 for iOS 26.

Checks, for a review and for code you write:

1. Check for core SwiftData issues using `references/core-rules.md`.
1. Check that predicates are safe and supported using `references/predicates.md`.
1. If the project uses CloudKit, check for CloudKit-specific constraints using `references/cloudkit.md`.
1. If the project targets iOS 18+, check for indexing opportunities using `references/indexing.md`.
1. If the project targets iOS 26+, check for class inheritance patterns using `references/class-inheritance.md`.
1. If the project has no `VersionedSchema` yet (`references/core-rules.md` says one is nearly always worth having), the schema changes between releases, or the code reads persistent history, check versioning, migration plans, and history handling using `references/migrations-and-history.md`.
1. If the project already uses Core Data, or shares a store between Core Data and SwiftData, follow `references/core-data-adoption.md`.
1. If the code does background persistence, uses `@ModelActor`, or passes models between actors, check `references/concurrency-and-actors.md`.

If doing partial work, load only the relevant reference files.


## Core Instructions

- Write for the project's Swift version. Where the project sets none, as in a new project, target Swift 6.2 or later, using modern Swift concurrency.
- The user strongly prefers to use SwiftData across the board. Do not suggest Core Data functionality unless it is a feature that cannot be solved with SwiftData.
- Do not introduce third-party frameworks unless the task allows them. If one seems necessary, ask whoever gave you the task (the orchestrator, when you work in a fleet): name the framework, say why, give your recommendation, ask once and wait for the answer. With nobody to ask, do not add it: record the question in your result and continue.
- Use a consistent project structure, with folder layout determined by app features.
- Some rules describe framework defects as they were when this skill was written: the predicates that build but fail at runtime in `references/predicates.md`, and the inverse-relationship rule in `references/core-rules.md`. If a build and a test in the project show that the pattern now works, report that and not the finding.


## Writing or improving code

Done when: the build passes, each changed predicate has a passing fetch test, each changed migration is proven on a store from the previous schema version, and your result says what changed, what you tested and what you could not test.

1. Run the checks above on the code you write or change, and make the changes directly. Do not return a findings report. Check: the changed code has no open finding from a loaded reference file.
2. Build the target with the project's own build command: the one the task names, or else the one in the project's README or scheme. Check: the build succeeds.
3. For each changed predicate, run a test that fetches from an in-memory container and checks the returned models. The `swiftdata-testing` skill has the container setup. Check: the test passes.
4. For a changed migration, open a store written by the previous schema version and check the migrated data. Check: the store opens and the data is as expected.
5. Report to whoever gave you the task: the changes by file, each test and its result, each change you could not test with the reason, and each assumption you made.


## When blocked

- The deployment target or Swift version is not in the build settings or `Package.swift`, or CloudKit use is not clear from the entitlements file and the `ModelConfiguration`: do not guess silently. Pick the most likely answer, work under it, and state it as an assumption in your result.
- The build or a test fails because of your change: fix it. After 2 failed attempts, stop and report what you tried and the error text.
- The build fails in code you did not touch: do not fix unrelated code. Report the error text and list your change as not tested.
- The project has no test target, or tests cannot run where you work: list each affected change as not tested, with the reason. Never report an untested change as tested.


## Review output

For a review, organize findings by file. For each issue:

1. State the file and relevant line(s).
2. Name the rule being violated.
3. Show a brief before/after code fix.

Skip files with no issues. End with a prioritized summary of the most impactful changes to make first: data loss and crashes, then incorrect behavior, then cost. State each assumption from "When blocked" after the summary.

Example output:

### Destination.swift

**Line 8: Add an explicit delete rule for relationships.**

Before:

```swift
var sights: [Sight]
```

After:

```swift
@Relationship(deleteRule: .cascade, inverse: \Sight.destination) var sights: [Sight]
```

**Line 22: Do not use `isEmpty == false` in predicates – it crashes at runtime. Use `!` instead.**

Before:

```swift
#Predicate<Destination> { $0.sights.isEmpty == false }
```

After:

```swift
#Predicate<Destination> { !$0.sights.isEmpty }
```

### DestinationListView.swift

**Line 5: `@Query` must only be used inside SwiftUI views.**

Before:

```swift
class DestinationStore {
    @Query var destinations: [Destination]
}
```

After:

```swift
class DestinationStore {
    var modelContext: ModelContext

    func fetchDestinations() throws -> [Destination] {
        try modelContext.fetch(FetchDescriptor<Destination>())
    }
}
```

### Summary

1. **Data loss (high):** Missing delete rule on line 8 of Destination.swift means sights will be orphaned when a destination is deleted.
2. **Crash (high):** `isEmpty == false` on line 22 will crash at runtime – use `!isEmpty` instead.
3. **Incorrect behavior (high):** `@Query` on line 5 of DestinationListView.swift only works inside SwiftUI views.

End of example.


## References

- `references/core-rules.md` - autosaving, relationships, delete rules, property restrictions, and FetchDescriptor optimization.
- `references/predicates.md` - supported predicate operations, dangerous patterns that crash at runtime, and unsupported methods.
- `references/cloudkit.md` - CloudKit-specific constraints including uniqueness, optionality, and eventual consistency.
- `references/indexing.md` - database indexing for iOS 18+, including single and compound property indexes.
- `references/class-inheritance.md` - model subclassing for iOS 26+, including @available requirements, schema setup, and predicate filtering.
- `references/migrations-and-history.md` - `VersionedSchema`, `SchemaMigrationPlan`, lightweight and custom stages, persistent history, and deletion tombstones.
- `references/core-data-adoption.md` - full, incremental, and coexisting Core Data to SwiftData adoption, with a migration checklist.
- `references/concurrency-and-actors.md` - `@ModelActor`, context isolation, passing identifiers across actors, undo limits, and history with concurrent writers.
