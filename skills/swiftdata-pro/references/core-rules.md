# Core rules

The three groups say when a rule becomes a finding. Their order is also the priority order for a review summary.

## Always a finding

The code will not build, crashes, loses data, or is quietly ignored.

- `ModelContext` and model instances must never cross actor boundaries. Model containers and persistent identifiers *are* sendable, so if you need a model instance to be transferred across actors you should send its identifier and re-fetch in the destination context. For more help with Swift concurrency, use the `swift-concurrency-pro` skill.
- When using `@Relationship` to define a relationship from one model to another, place the macro on one side of the relationship only. Trying to use it on both sides causes a circular reference.
- Persistent identifiers are temporary before they are saved for the first time. Temporary IDs start with a lowercase “t”, and a model will be given a new ID after it is saved for the first time. As a result, you must save an object before relying on its ID.
- Do not attempt to use the property name `description` in any `@Model` class; it is explicitly disallowed.
- Do not attempt to add property observers to `@Model` classes; they will be quietly ignored.
- `@Transient` properties are not persisted, and must have a default value. They reset to that default when the object is fetched from the store. If the value is derived from other stored properties, using a computed property is usually a better idea – use `@Transient` only if the value is expensive to produce. A missing default value is the finding; the computed-property preference is advice.
- Give every relationship an explicit delete rule. This is most commonly `@Relationship(deleteRule: .cascade)`, but others are available. The default is `.nullify`, which sets the related model's reference to nil when the parent is deleted. This can leave orphaned objects or crash if the property is non-optional.
- Specify the exact inverse relationship in the `@Relationship` macro, on one side of the pair only: `inverse:` on both sides does not build ("Circular reference resolving attached macro"). SwiftData frequently gets inferred inverse relationships wrong (a framework defect when this was written).
- Do not attempt to use `@Query` outside of SwiftUI views; it is designed to work specifically *inside* views, and will not operate correctly outside. For more help with SwiftUI, use the `swiftui-pro` skill.
- Do not write `#Unique` more than once per model; you can only have one, placed inside the model class. If you need multiple uniqueness constraints, pass them as separate key path arrays in a single `#Unique`, e.g. `#Unique<Foo>([\.email], [\.username])`.
- Enum properties stored in a model must conform to `Codable`.
- A project with no `VersionedSchema` and migration plan: it is nearly always a good idea to have a specific migration schema in place, even if the project is only dealing with lightweight migrations. Report it once per project, not once per model, and rank it below crashes and data loss.

## A finding only when the code shows the cost

Report these only when you can point at the code that pays the cost. Without it, they are nitpicks.

- Autosave timing is unpredictable. Call `save()` explicitly wherever a lost write would be a bug. A missing `save()` is a finding where the code relies on the write being stored, such as reading a persistent identifier or handing the data to another context or process.
- If the code fetches models only to count them, use `ModelContext.fetchCount()` with a fetch descriptor. This will *not* live update if the data changes unless something else triggers the update, such as `@Query`, so it should be used carefully.
- If a fetch is followed by code that reads a relationship of each result, set `relationshipKeyPathsForPrefetching` on the `FetchDescriptor`. It’s an empty array by default, but if you know certain relationships will be used it’s more efficient to fetch them upfront.
- If a fetch of a large model is followed by code that uses only a few of its properties, set `propertiesToFetch` so that only those are fetched. (It fetches all properties by default.)

## Background facts

Not findings on their own. Use them to judge the code and to write fixes.

- There is no need to check `modelContext.hasChanges` before saving; just call `save()` directly. Remove the check when you touch the code, but do not report it on its own.
- `@Attribute(.externalStorage)` is a *suggestion*, not a *requirement*, and only applies to properties of type `Data` – SwiftData will do what it thinks is best.
- Enums with associated values are supported as model properties.
