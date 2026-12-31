# Migrations and History

Goal: no user loses data on an upgrade from any shipped version of the schema.

## Schema Evolution Strategy

Done when: every shipped schema has a `VersionedSchema`, the plan lists every version and has a stage between each pair, and a store written by the previous version opens with its data intact.

1. Model each version explicitly with `VersionedSchema`. Check: the models of the shipped schema are kept unchanged in their own version.
2. Define a `SchemaMigrationPlan` that lists those versions. Check: every `VersionedSchema` is in `schemas`.
3. Pick the stage between each pair of versions: `MigrationStage.lightweight(...)` when automatic migration can make the change, `MigrationStage.custom(...)` when it cannot. This file does not list which changes are lightweight, and has no custom-stage example: read both on the `MigrationStage` page below for the project's SDK. For a renamed property, `originalName` preserves continuity. `hashModifier` does not map an old name: read its documentation before you use it.
4. Prove the stage: open a store written by the previous version and check the migrated data. Check: the store opens and each migrated record has the expected values. A lightweight stage that fails this test needs a custom stage.

If you cannot tell whether a change is lightweight, do not guess: step 4 decides. If step 4 cannot be run, report the migration as not tested.

Do not use `#Unique` or `@Attribute(.unique)` in a store that syncs with CloudKit; see `references/cloudkit.md`.

## Migration Plan Skeleton

```swift
enum AppMigrationPlan: SchemaMigrationPlan {
    static var schemas: [any VersionedSchema.Type] {
        [SchemaV1.self, SchemaV2.self]
    }

    static var stages: [MigrationStage] {
        [.lightweight(fromVersion: SchemaV1.self, toVersion: SchemaV2.self)]
    }
}
```

## Persistent History Usage

Use history when you need cross-process or temporal change tracking (widgets, intents, extensions, background writers).

- Fetch by token and/or author with `HistoryDescriptor`.
- Store the latest token only after the changes were processed successfully. A reader that never stores its token is a finding: it processes the same history again.
- Filter transaction changes to only the model types and attributes the reader uses.
- Delete stale transactions to reclaim disk.

## Deletion Tombstones

If deleted models must remain externally identifiable:

- mark key fields with `@Attribute(.preserveValueOnDeletion)`,
- read preserved values from delete change tombstones.

## Operational Risks

- `historyTokenExpired` means requested history was already deleted. A history reader that does not handle this error is a finding.
- Rebuild token baseline after cleanup or retention-window changes.
- Code that deletes history before every consumer has processed it is a finding: check each consumer's stored token before the cleanup.

## Primary Documentation

Open these when step 3 sends you here, or when a rule here seems out of date for the project's SDK.

- https://developer.apple.com/documentation/swiftdata/schemamigrationplan
- https://developer.apple.com/documentation/swiftdata/versionedschema
- https://developer.apple.com/documentation/swiftdata/migrationstage
- https://developer.apple.com/documentation/swiftdata/fetching-and-filtering-time-based-model-changes
- https://developer.apple.com/documentation/swiftdata/historydescriptor
- https://developer.apple.com/documentation/updates/swiftdata
