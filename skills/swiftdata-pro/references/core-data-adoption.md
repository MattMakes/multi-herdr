# Core Data Adoption

Scope: use this file only when the task is to move from Core Data to SwiftData, or the project already runs both stacks. Do not propose a migration that nobody asked for.

## Adoption Paths

There are three patterns. Whoever gave you the task decides the path; you recommend one and give the reason.

1. Full conversion from Core Data to SwiftData. Fits when the whole persistence layer can change and be tested in one release.
2. Incremental migration by feature/module. Fits when a full conversion is too much release risk: convert one feature at a time.
3. Coexistence (for example host app on Core Data, widget on SwiftData). Fits when one part must stay on Core Data in this release, such as a host app that cannot change while a new extension is added.

## Model Mapping Guidance

- Keep entity names, key attributes, and relationships aligned when migrating incrementally.
- Use `@Model` classes as the SwiftData model layer.
- Keep relationship and delete-rule semantics equivalent during migration.

## Coexistence Practices

When Core Data and SwiftData coexist:

- Use namespaced Core Data classes (`CDTrip`, etc.) to avoid class name collisions.
- Point both stacks to the same store URL when shared persistence is required.
- Enable persistent history tracking in the Core Data stack (`NSPersistentHistoryTrackingKey`) to match SwiftData expectations.

## Cross-Process Change Detection

For host app and widget workflows:

- Prefer consuming SwiftData persistent history over duplicate "unread" fields or side-channel storage.
- Track history token progress and process only relevant model updates.

## Migration Checklist

Run each check and report its result. A check you cannot run is reported as not tested, with the reason.

- Store path: both stacks resolve the same store URL inside the app group container. Compare the two URLs.
- Same dataset: write a record through Core Data, fetch it through SwiftData and compare the fields. Then do the reverse.
- Deletes and relationships: delete a parent record through each stack, and check through the other stack that the related records follow the delete rule.
- Extension updates: make a change from the extension and check that the main app UI shows it.
- Expired token: run the history reader with a stored token whose history was deleted. It must recover as designed, and not crash or skip changes silently.

## Primary Documentation

Open these only when a rule here seems out of date for the project's SDK.

- https://developer.apple.com/documentation/coredata/adopting-swiftdata-for-a-core-data-app
- https://developer.apple.com/documentation/swiftdata/fetching-and-filtering-time-based-model-changes
