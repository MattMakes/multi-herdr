# Concurrency and Actors

Each rule names the code pattern to look for, what goes wrong, and the fix.

## Isolation Model

- A view or other UI code that reads or edits models through a context other than `mainContext` is a finding: UI-bound operations use `mainContext`.
- A long-running write on `mainContext` is a finding. "Long-running" means a write that loops over a whole collection or waits on the network or a file, such as an import or a sync. Move it to a `@ModelActor`.

## Model Actors

`@ModelActor` creates an actor-isolated persistence service: access to its model operations is serialized, and its context is not shared by accident.

Pattern (a `Trip` is a model, so the actor takes plain values, not a model instance):

```swift
@ModelActor
actor TripStore {
    func saveTrip(name: String, startDate: Date) throws {
        modelContext.insert(Trip(name: name, startDate: startDate))
        try modelContext.save()
    }
}
```

- Do not add `@concurrent` to persistence methods. An actor already runs its work off the main actor. Use `@concurrent` only for CPU-bound work that must leave the caller's actor.
- Under CloudKit, a background writer still follows the CloudKit rules in `references/cloudkit.md`: no `#Unique`, defaults or optionals on every property, and eventual consistency.

## Context Boundaries

The rule is in `references/core-rules.md`: a `ModelContext` and a model instance never cross an actor boundary. These are the patterns that break it:

- A method on a `@ModelActor` that takes or returns a `@Model` instance, or a task that captures a model instance from another actor. Fix: pass the identifier (`persistentModelID`) or plain values, and re-fetch in the receiving context.
- A `ModelContext` that is stored in one place and used from more than one actor. Fix: pass the sendable `ModelContainer`, and let each actor own its context.

## Undo and Concurrency

- An edit that the user must be able to undo, made in a background context, is a finding: automatic undo/redo integration is tied to main-context save flows, and a background context is not a drop-in replacement. Make that edit through `mainContext`.

## History with Concurrent Writers

This applies only when the code reads persistent history and more than one writer saves to the store (the app, a widget, a background actor).

- Each writer sets its own `modelContext.author`. A writer with no author is a finding, because the reader cannot tell the writers apart.
- The reader filters fetched history by token and author, so that it skips changes it has already processed and changes it wrote itself.

## Primary Documentation

Open these only when a rule here seems out of date for the project's SDK.

- https://developer.apple.com/documentation/swiftdata/concurrencysupport
- https://developer.apple.com/documentation/swiftdata/modelactor()
- https://developer.apple.com/documentation/swiftdata/modelactor
- https://developer.apple.com/documentation/swiftdata/modelexecutor
- https://developer.apple.com/documentation/swiftdata/defaultserialmodelexecutor
