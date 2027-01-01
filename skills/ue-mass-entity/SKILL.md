---
name: ue-mass-entity
description: "Use when writing or debugging Mass Entity ECS code in Unreal Engine C++ — processors, queries, fragments, tags, observers, traits, spawning and large-scale agent simulation. Also use when the user mentions 'MassEntity', 'UMassProcessor', 'FMassEntityQuery', 'ForEachEntityChunk', 'FMassEntityManager', 'FMassFragment', 'FMassTag', 'FTransformFragment', 'UMassObserverProcessor', 'ObservedTypes', 'Defer', 'archetype', 'AMassSpawner', 'entity config asset', 'MassCrowd', 'ISM crowd', 'entity relations', or 'thousands of agents'. For State Tree behavior on entities, see ue-state-trees; for ZoneGraph and Smart Objects, see ue-ai-navigation; for thread-safety rules, see ue-async-threading."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Mass Entity

Mass is Unreal's Entity Component System (ECS) for simulating thousands of agents with cache-friendly data and multi-threaded processors. The model: an entity is only an id. Fragments are its data columns and tags are markers with no data. The set of fragment and tag types on an entity is its archetype. Entities of one archetype are stored together in memory chunks, each fragment type contiguous. A processor is a function that runs over every chunk that matches a query.

The core is the always-available runtime modules `MassEntity` and `MassCore` (plus `MassSignals`, `MassEngine`). Spawning, representation, movement, level of detail (LOD), replication and actor bridging come from the **MassGameplay** plugin, navigation and behavior from **MassAI** and **MassCrowd** (all three Experimental in 5.8).

Terms from neighbouring skills: ISM (Instanced Static Mesh), State Tree (the state machine asset that drives entity behavior), ZoneGraph (the lanes that crowd entities follow), PCG (Procedural Content Generation), GAS (Gameplay Ability System).

## Context

Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, GAS/networking setup). The path is relative to the Unreal project root, the folder with the `.uproject`; the `ue-project-context` skill creates the file. If it is missing, do not stop: read the `.uproject` for the engine version (`EngineAssociation`) and the enabled plugins, and the module's `Build.cs` for the module name and its dependencies.

**Engine version.** Every signature, enum value, header path, deprecation version and "Experimental" label here is a **UE 5.8** fact. Check the project's engine version first. If it is not 5.8, treat each one as a hint and confirm it in that engine's Mass headers (folders: top of the patterns file) before you write it. A `UE_DEPRECATED` macro gives the version, and its message usually names the replacement. Where a header and this skill differ, the header wins: follow it and say so in your result.

These rules hold on any engine version; the API names are their 5.8 form:

- A composition change moves the entity to another archetype and every held view dangles: inside iteration, defer it.
- A query declares everything its processor reads or writes, with the true access. Views and parallel safety depend on it.
- A handle or a view is no proof that the entity is alive: ask the entity manager, and build a fresh view at each use.
- A wrong processor name in an ordering is no error: the ordering is silently lost.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code.

| Request is about… | Go to |
|---|---|
| Build.cs, includes, "enable the plugin" | [Modules and Build.cs](#modules-and-buildcs) |
| Declaring fragments, tags, shared/chunk data | [Fragments, Tags and Archetypes](#fragments-tags-and-archetypes) |
| Creating/destroying entities, direct mutation | [FMassEntityManager](#fmassentitymanager) |
| Writing a processor, scheduling, phases | [UMassProcessor](#umassprocessor) |
| Selecting entities, requirements, filtering | [FMassEntityQuery](#fmassentityquery) |
| Reading/writing fragment data in a loop | [Iteration and FMassExecutionContext](#iteration-and-fmassexecutioncontext) |
| Serial or parallel, subsystem access | [Thread Safety and Parallel Iteration](#thread-safety-and-parallel-iteration) |
| Adding/removing fragments during iteration | [Deferred Commands](#deferred-commands) |
| Reacting to fragment/tag add or remove | [UMassObserverProcessor](#umassobserverprocessor) |
| One entity outside a processor, fluent build | [Single-Entity Access and FEntityBuilder](#single-entity-access-and-fentitybuilder) |
| Parent/child links, archetype grouping | [Relations and Archetype Groups](#relations-and-archetype-groups) |
| Traits, config assets, `AMassSpawner` | [Traits, Config Assets and Spawning](#traits-config-assets-and-spawning) |
| ISM rendering, LOD, actor promotion | [Representation and LOD](#representation-and-lod) |
| Crowds, lanes, entity AI | [Crowd, Navigation and Behavior](#crowd-navigation-and-behavior) |
| Old Mass code, a migration | [Deprecated - do not use](#deprecated---do-not-use) |
| Debugging | [Common Mistakes](#common-mistakes): match the symptom |
| Proving a processor or spawner change works | [Verify](#verify) |

Each section gives the rule and a fragment. The full templates are in [mass-entity-patterns.md](references/mass-entity-patterns.md) ("the patterns file" below); built-in types, fields and enum values are in [mass-fragment-reference.md](references/mass-fragment-reference.md) ("the fragment reference").

## Order of Work

The usual job: "add a behaviour to a crowd". A **code** step edits text files. An **editor** step changes an asset or a level in the Unreal editor: do it only if you have a tool that drives the editor; otherwise write the exact steps in your result for whoever gave you the task.

1. **code** - Add the modules to `Build.cs` and enable the plugins in the `.uproject`.
2. **code** - Declare the fragments and tags.
3. **code** - Put them on entities: a trait's `BuildTemplate`, or `FEntityBuilder` for entities made in code.
4. **editor** - Add the trait to a `UMassEntityConfigAsset` and reference it from an `AMassSpawner` in the level.
5. **code** - Write the processor and its query, and order it against the processors it depends on.
6. **code** - Defer every structural change, and run the check list in Thread Safety and Parallel Iteration if it is not serial.
7. Verify.

## Modules and Build.cs

There is no MassEntity plugin to enable. `MassEntity` and `MassCore` are runtime modules that ship with the engine: add them to `Build.cs` and they link. Only the gameplay layers are plugins, and those must be enabled in the `.uproject`.

```cs
PublicDependencyModuleNames.AddRange(new string[] {
    "Core", "CoreUObject", "Engine",
    "MassEntity",          // manager, processors, queries, commands, relations
    "MassCore",            // FMassFragment/FMassTag bases, FTransformFragment, traits
    "MassSignals",         // UMassSignalSubsystem, UMassSignalProcessorBase
    "MassCommon",          // UE::Mass::ProcessorGroupNames      (MassGameplay)
    "MassSpawner",         // UMassEntityTraitBase, AMassSpawner  (MassGameplay)
    "MassMovement",        // FMassVelocityFragment               (MassGameplay)
    "MassRepresentation",  // ISM visualization + LOD             (MassGameplay)
    "MassActors",          // UMassAgentComponent, actor bridging (MassGameplay)
    "MassNavigation",      // FMassMoveTargetFragment             (MassAI)
});
```

Include paths that moved into `MassCore` are namespaced under `Mass/`: `Mass/EntityElementTypes.h`, `Mass/EntityFragments.h`, `Mass/EntityHandle.h`, `Mass/ExternalSubsystemTraits.h`, `Mass/ArchetypeGroup.h`. `MassEntityTypes.h` still pulls the element bases in transitively; prefer the explicit `Mass/` path.

For `USTRUCT` and `UCLASS` reflection rules and module layout, use `ue-cpp-foundations`.

## Fragments, Tags and Archetypes

| Concept | Base / type | Purpose |
|---|---|---|
| Entity | `FMassEntityHandle` | Index + SerialNumber identity handle |
| Fragment | `FMassFragment` | Per-entity mutable data |
| Sparse fragment | `FMassSparseFragment` | Per-entity data stored outside the archetype (no entity move on add) |
| Tag | `FMassTag` | Zero-size marker used for filtering |
| Sparse tag | `FMassSparseTag` | Marker added/removed without an archetype change |
| Chunk fragment | `FMassChunkFragment` | One instance per memory chunk |
| Shared fragment | `FMassSharedFragment` | Mutable value shared by entities that reference it |
| Const shared fragment | `FMassConstSharedFragment` | Immutable shared configuration |
| Archetype | `FMassArchetypeHandle` | A unique fragment/tag composition |

All derive from `FMassElement` (`Mass/EntityElementTypes.h`). Each is a `USTRUCT()` with `GENERATED_BODY()`, for example `struct FMyDeadTag : public FMassTag { GENERATED_BODY() };`. All kinds but the sparse fragment are in the patterns file (Element type declarations); the `FMy...` types here come from there.

Entities with the same composition share an archetype, and each fragment type is stored contiguously per chunk. Adding or removing a fragment or tag moves the entity to another archetype: that is why structural change is deferred during iteration. Sparse fragments and sparse tags exist precisely to avoid that move.

Which kind to declare is your decision. A value per entity is an `FMassFragment`. One value for a group of entities is an `FMassSharedFragment`, or an `FMassConstSharedFragment` when it is fixed configuration. Data or a marker that is added and removed often on a live entity is sparse, because it causes no archetype move.

## FMassEntityManager

`FMassEntityManager` is not a `UObject`; it is a struct deriving from `TSharedFromThis<FMassEntityManager>` and `FGCObject`. Reach it through `UMassEntitySubsystem` (a `UMassSubsystemBase`, itself a `UWorldSubsystem`) or through `UE::Mass::Utils`.

```cpp
#include "MassEntitySubsystem.h"
#include "MassEntityManager.h"

UMassEntitySubsystem* MassSubsystem = GetWorld()->GetSubsystem<UMassEntitySubsystem>();
FMassEntityManager& EntityManager = MassSubsystem->GetMutableEntityManager();
// const access: MassSubsystem->GetEntityManager()
// free function: UE::Mass::Utils::GetEntityManagerChecked(*GetWorld())
```

```cpp
FMassEntityHandle Entity = EntityManager.CreateEntity(ArchetypeHandle);

FMassEntityHandle Reserved = EntityManager.ReserveEntity();
EntityManager.BuildEntity(Reserved, ArchetypeHandle);

// Batch creation: hold the returned context until observers should fire.
TArray<FMassEntityHandle> Entities;
TSharedRef<FMassEntityManager::FEntityCreationContext> CreationContext =
    EntityManager.BatchCreateEntities(ArchetypeHandle, 5000, Entities);

EntityManager.DestroyEntity(Entity);
EntityManager.BatchDestroyEntities(Entities);
```

`FMassEntityHandle::IsSet()` (and its alias `IsValid()`) only reports that Index and SerialNumber are non-zero. To ask whether an entity really exists, use the manager:

```cpp
EntityManager.IsEntityValid(Handle);   // handle refers to a live entity
EntityManager.IsEntityBuilt(Handle);   // reserved handle has been built
EntityManager.IsEntityActive(Handle);  // valid and built
```

Outside processor iteration, direct structural mutation is legal. The add/tag/swap calls take `TNotNull<const UScriptStruct*>` (`RemoveFragmentFromEntity` in `MassEntityManager.h` still takes a plain `const UScriptStruct*`), so pass `T::StaticStruct()` and never a possibly-null pointer.

```cpp
EntityManager.AddFragmentToEntity(Handle, FMyHealthFragment::StaticStruct());
EntityManager.RemoveFragmentFromEntity(Handle, FMyHealthFragment::StaticStruct());
EntityManager.AddTagToEntity(Handle, FMyDeadTag::StaticStruct());
EntityManager.RemoveTagFromEntity(Handle, FMyDeadTag::StaticStruct());
EntityManager.SwapTagsForEntity(Handle, FMyAliveTag::StaticStruct(), FMyDeadTag::StaticStruct());
```

Entity storage is concurrent: `FMassEntityManager::Initialize(const FMassEntityManagerStorageInitParams&)` takes `FMassEntityManager_InitParams_Concurrent` (`MaxEntityCount`, `MaxEntitiesPerPage`) and builds a `FConcurrentEntityStorage`. The subsystem does this for you; only standalone managers need the call.

## UMassProcessor

Subclass `UMassProcessor`, construct the query with `*this` so it registers itself, and override the two virtuals exactly as declared.

```cpp
virtual void ConfigureQueries(const TSharedRef<FMassEntityManager>& EntityManager) override;
virtual void Execute(FMassEntityManager& EntityManager, FMassExecutionContext& Context) override;
FMassEntityQuery MovementQuery;   // constructor initializer list: MovementQuery(*this)
```

In the constructor set `ProcessingPhase` (an `EMassProcessingPhase`), `ExecutionFlags` (`static_cast<int32>(EProcessorExecutionFlags::AllNetModes)`), `ExecutionOrder` and `bRequiresGameThreadExecution`. Full header and source: the patterns file (Processor). Enum values: the fragment reference (Enums).

`FMassProcessorExecutionOrder` carries `ExecuteInGroup` (an `FName`) plus `ExecuteBefore` and `ExecuteAfter` arrays of processor or group names. A processor's name is its class `FName` without the `U` prefix, so prefer `UOther::StaticClass()->GetFName()`: the dependency solver (`MassProcessorDependencySolver.cpp`) turns a mistyped name into a dummy node with only a Log-verbosity message, so the ordering is silently lost. Named groups come from `UE::Mass::ProcessorGroupNames` (`MassCommonTypes.h`): `UpdateWorldFromMass`, `SyncWorldToMass`, `Behavior`, `Tasks`, `Avoidance`, `ApplyForces`, `Movement`.

## FMassEntityQuery

Declare requirements in `ConfigureQueries`, never in the constructor, because the query is bound to the entity manager just before `ConfigureQueries` runs. Queries built with `FMassEntityQuery(UMassProcessor& Owner)` are already registered; a default-constructed member still needs `RegisterQuery(Query)`.

```cpp
// inside ConfigureQueries: one line per kind of requirement
MovementQuery.AddRequirement<FTransformFragment>(EMassFragmentAccess::ReadWrite, EMassFragmentPresence::All);
MovementQuery.AddRequirement<FMyHealthFragment>(EMassFragmentAccess::ReadOnly, EMassFragmentPresence::Optional);
MovementQuery.AddTagRequirement<FMyDeadTag>(EMassFragmentPresence::None);
MovementQuery.AddSharedRequirement<FMySquadSharedFragment>(EMassFragmentAccess::ReadOnly, EMassFragmentPresence::All);
MovementQuery.AddConstSharedRequirement<FMassMovementParameters>(EMassFragmentPresence::All);
MovementQuery.AddSubsystemRequirement<UMassSignalSubsystem>(EMassFragmentAccess::ReadWrite);
```

| `EMassFragmentAccess` | Meaning |
|---|---|
| `None` | Filter only, no data binding |
| `ReadOnly` | Read through `GetFragmentView<T>()` (`TConstArrayView`) |
| `ReadWrite` | Read/write through `GetMutableFragmentView<T>()` (`TArrayView`) |

| `EMassFragmentPresence` | Meaning |
|---|---|
| `All` | Every listed element must be present |
| `Any` | At least one `Any`-marked element must be present |
| `None` | The element must be absent |
| `Optional` | Bound when present, skipped when absent |

`AddChunkRequirement<T>(Access, Presence)` binds a `FMassChunkFragment`. `SetChunkFilter(const FMassChunkConditionFunction&)` takes a `TFunction<bool(const FMassExecutionContext&)>` evaluated once per chunk, so the predicate may read chunk fragments, shared fragments and constant data, never per-entity fragments.

## Iteration and FMassExecutionContext

```cpp
MovementQuery.ForEachEntityChunk(Context, [](FMassExecutionContext& Context)
{
    const TArrayView<FTransformFragment> Transforms = Context.GetMutableFragmentView<FTransformFragment>();
    const TConstArrayView<FMassVelocityFragment> Velocities = Context.GetFragmentView<FMassVelocityFragment>();
    for (int32 Index = 0; Index < Context.GetNumEntities(); ++Index) { /* Transforms[Index], Velocities[Index] */ }
});
```

The lambda takes only `FMassExecutionContext&`; there is no entity-manager parameter. Other accessors: `GetEntities()` (`TConstArrayView<FMassEntityHandle>`), `GetFragmentView<T>()`, `GetMutableFragmentView<T>()`, `GetChunkFragment<T>()`, `GetConstSharedFragment<T>()`, `GetMutableSharedFragment<T>()`, `GetDeltaTimeSeconds()`, `GetSubsystem<T>()`, `GetMutableSubsystem<T>()` and `Defer()`.

**Time-slicing:** `ForEachEntityChunk(Context, Limiter, Lambda)` takes a `UE::Mass::FExecutionLimiter&` built from an entity count, stops once that many entities have been visited (always finishing the current chunk) and resumes from the stored position on the next call. Keep the limiter alive across frames as a processor member: a fresh one restarts from the beginning, and the limiter does not notice entities created or destroyed between calls.

## Thread Safety and Parallel Iteration

Serial or parallel is your decision. Start with `ForEachEntityChunk`. Use `ParallelForEachEntityChunk(Context, Lambda, FMassEntityQuery::EParallelExecutionFlags::Default)` (flags `Default`, `Force`, `AutoBalance`, nested enum in `MassEntityQuery.h`) only when every line of this check list holds:

- Every fragment the lambda reads or writes is declared in the query with its true access.
- The lambda touches no `UObject` and no other game-thread-only data.
- Every subsystem it uses is declared through `AddSubsystemRequirement` and has a `TMassExternalSubsystemTraits` specialisation that states the truth.
- Every structural change goes through `Context.Defer()`.

If a line fails or you cannot tell, stay serial. A processor that must touch `UObject`s sets `bRequiresGameThreadExecution = true`.

The traits live in `Mass/ExternalSubsystemTraits.h`. `TMassExternalSubsystemTraits` defaults `GameThreadOnly = true`, so a subsystem that is safe off the game thread must opt out. `TMassSharedFragmentTraits` defaults `GameThreadOnly = false`. `TMassFragmentTraits` has no threading flag, only `AuthorAcceptsItsNotTriviallyCopyable = false`. Specialise only when the default is wrong; the template is in the patterns file (Subsystem thread-safety traits). Fundamentals: `ue-async-threading`.

## Deferred Commands

Inside `ForEachEntityChunk` never mutate composition through the entity manager: the entity moves archetype and the views you are holding dangle. Queue the change on `Context.Defer()`.

```cpp
// inside the chunk lambda; Entities is Context.GetEntities()
Context.Defer().SwapTags<FMyAliveTag, FMyDeadTag>(Entities[Index]);
Context.Defer().RemoveFragment<FMyHealthFragment>(Entities[Index]);
```

Convenience calls on `FMassCommandBuffer`: `AddFragment<T>`, `RemoveFragment<T>`, `AddTag<T>`, `RemoveTag<T>`, `SwapTags<TOld, TNew>`, `AddElements<T...>`, `RemoveElements<T...>`, `DestroyEntity`, `DestroyEntities`. The add/remove helpers forward to `FMassCommandAddElements<T...>` / `FMassCommandRemoveElements<T...>`, which handle any mix of fragments and tags in a single entity move (`SwapTags` uses `FMassCommandSwapTagsInternal`).

To add a fragment *and* its value, push the command type directly: `Context.Defer().PushCommand<FMassCommandAddFragmentInstances<FMyHealthFragment>>(Entity, FMyHealthFragment{});`

For arbitrary deferred work push a lambda through `FMassDeferredCommand<OpType>`: `Context.Defer().PushCommand<FMassDeferredSetCommand>([Entity](FMassEntityManager& Manager) { ... });` (aliases `FMassDeferredCreate/Add/Remove/ChangeComposition/Set/DestroyCommand` in `MassCommands.h`). For a reusable typed command, subclass `FMassBatchedCommand`, override `Run(FMassEntityManager&)` (the const `Execute` is `UE_DEPRECATED(5.7)`) and call `PushUniqueCommand(TUniquePtr<FMassBatchedCommand>&&)`.

Commands flush by `EMassCommandOperationType` bucket, not enum order: `Create` → `Add` → `ChangeComposition` → `Set` → `Remove` and `Destroy` (one shared bucket, push order) → the unclassified `None` last (the flush in `MassCommandBuffer.cpp`). That ordering guarantees entities exist before they are modified and fragments exist before values are written.

## UMassObserverProcessor

Observers run when an observed fragment or tag is added or removed. Fill `ObservedTypes` (an array: one observer can watch several types) and `ObservedOperations`.

```cpp
// in the constructor
ObservedTypes.Add(FMyHealthFragment::StaticStruct());
ObservedOperations = EMassObservedOperationFlags::Add;
```

`Add` is `AddElement | CreateEntity` and `Remove` is `RemoveElement | DestroyEntity`. Use them unless you deliberately want to ignore entity creation: `AddElement` alone does not fire for entities that are born with the fragment. Full flag list: the fragment reference (Enums).

Override `Register()` to customise which types get registered, and read them back with `GetObservedTypes()` or `GetSingleObservedTypeChecked()`. Full template: the patterns file (Observer processor).

## Single-Entity Access and FEntityBuilder

`FMassEntityView` gives typed access to one entity. It is transient: archetype memory relocates, so build a fresh view every time and never cache one.

```cpp
FMassEntityView View(EntityManager, Handle);   // only after EntityManager.IsEntityValid(Handle)
FMyHealthFragment* Health = View.GetFragmentDataPtr<FMyHealthFragment>();   // nullptr when absent
const bool bDead = View.HasTag<FMyDeadTag>();
```

`UE::Mass::FEntityBuilder` (`MassEntityBuilder.h`) composes an entity fluently and commits once, which beats repeated `AddFragmentToEntity` calls.

```cpp
UE::Mass::FEntityBuilder Builder(EntityManager);
Builder.Add<FTransformFragment>(SpawnTransform);
Builder.Add<FMyAliveTag>();
Builder.GetOrCreate<FMyHealthFragment>().Current = 50.f;
const FMassEntityHandle NewEntity = Builder.Commit();
```

`SetForceDeferredCommit(true)` routes the commit through the command buffer; `CommitAndReprepare()` reuses the builder for the next entity.

## Relations and Archetype Groups

Relations model typed links between entities. A relation type derives from `FMassRelation` (itself an `FMassTag`); the engine ships `FMassChildOfRelation` with `FMassChildOfFragment` in `Relations/MassChildOf.h`. Instances are created and queried through `UE::Mass::FRelationManager`, reached with `EntityManager.GetRelationManager()`.

```cpp
UE::Mass::FRelationManager& Relations = EntityManager.GetRelationManager();   // MassRelationManager.h
Relations.CreateRelationInstance<FMassChildOfRelation>(ChildEntity, ParentEntity);
TArray<FMassEntityHandle> Children = Relations.GetRelationSubjects(FMassChildOfRelation::StaticStruct(), ParentEntity);
```

Deferred equivalent: `Context.Defer().PushCommand<FMassCommandMakeRelation<FMassChildOfRelation>>(ChildEntity, ParentEntity)`. Builders take `AddRelation<T>(OtherEntity)`.

Archetype groups let a query process archetypes in a controlled order: `EntityManager.FindOrAddArchetypeGroupType(GroupName)`, then `EntityManager.BatchGroupEntities(GroupHandle, Entities)`, then `Query.GroupBy(GroupType)`, optionally with a sort predicate. The types are in `Mass/ArchetypeGroup.h`; the code is in the patterns file (Archetype groups).

## Traits, Config Assets and Spawning

`UMassEntityConfigAsset` (a `UDataAsset`) holds a list of traits that build an entity template. Traits subclass `UMassEntityTraitBase` and implement `BuildTemplate`; both virtuals are const and `ValidateTemplate` takes three parameters.

The trait header and source, and the list of `FMassEntityTemplateBuildContext` methods (`AddFragment<T>()`, `AddTag<T>()` and the rest), are in the patterns file (Custom trait).

`UMassAssortedFragmentsTrait` (`MassAssortedFragmentsTrait.h`) adds an editor-authored list of fragments and tags without any C++. `AMassSpawner` references config assets through `EntityTypes` and drives `Count`, `DoSpawning()` and `DoDespawning()`. When a PCG graph or ISM authoring places the spawn points, build that side with `ue-procedural-generation`.

## Representation and LOD

`UMassRepresentationSubsystem` pools Instanced Static Mesh (ISM) components and spawned actors so thousands of entities render without one actor each.

Each entity is shown as one `EMassRepresentationType` (a spawned actor, an instanced mesh or nothing) chosen by its `EMassLOD::Type` and `EMassVisibility`; the values are in the fragment reference (Enums). `UMassMovableVisualizationTrait` and `UMassStationaryVisualizationTrait` configure meshes, actor classes and LOD distances. Animation of promoted actors and skinned instances belongs to `ue-animation-system`. The actor and component side of `UMassAgentComponent` belongs to `ue-actor-component-architecture`.

## Crowd, Navigation and Behavior

`UMassCrowdSubsystem` (MassCrowd, Experimental in 5.8) tracks ZoneGraph lane occupancy, density and waiting slots. Entities carry `FMassCrowdTag` and `FMassCrowdLaneTrackingFragment`; `UMassCrowdMemberTrait` wires them up. The subsystem's `TMassExternalSubsystemTraits` set `GameThreadOnly = false`, so parallel processors may declare it via `AddSubsystemRequirement`.

Movement targets live in `FMassMoveTargetFragment` (`MassNavigationFragments.h`, module `MassNavigation`). ZoneGraph itself and Smart Objects are covered by `ue-ai-navigation`.

Entity behavior runs on State Trees: `UMassStateTreeTrait` attaches the asset, `UMassStateTreeProcessor` derives from `UMassSignalProcessorBase` and ticks only signalled entities, and `FMassStateTreeSharedFragment` is a const shared fragment. Signal an entity with `UMassSignalSubsystem::SignalEntity(FName SignalName, FMassEntityHandle Entity)`: signal name first. Task and evaluator authoring belongs to `ue-state-trees`.

To drive full Mover pawns from entities, use the `MoverIntegrations` traits described in `ue-mover` (Integration Points).

## Deprecated - do not use

The first 7 rows are met by any processor or observer.

| Do not emit | Use in 5.8 | Deprecated in, header |
|---|---|---|
| `virtual void ConfigureQueries()` | `ConfigureQueries(const TSharedRef<FMassEntityManager>&)` | 5.6, `MassProcessor.h` |
| `ForEachEntityChunk(EntityManager, Context, Fn)` | `ForEachEntityChunk(Context, Fn)` | 5.6, `MassEntityQuery.h` |
| `FMassEntityQuery Query{ FMyFragment::StaticStruct() };` | `FMassEntityQuery Query{*this};` + requirements in `ConfigureQueries` | 5.6, `MassEntityQuery.h` |
| `ObservedType = T::StaticStruct();` | `ObservedTypes.Add(T::StaticStruct());` | 5.8, `MassObserverProcessor.h` |
| `Operation = EMassObservedOperation::AddElement;` | `ObservedOperations = EMassObservedOperationFlags::Add;` | 5.7, `MassObserverProcessor.h` |
| `Defer().AddTag_RuntimeCheck<T>()` and the other `*_RuntimeCheck` calls | `Defer().AddTag<T>()`, `AddFragment<T>()`, `RemoveFragment<T>()`, `RemoveTag<T>()`, `SwapTags<A,B>()` | 5.8, `MassCommandBuffer.h` |
| `#include "MassExternalSubsystemTraits.h"`, `"MassEntityElementTypes.h"`, `"MassEntityFragments.h"`, `"MassEntityHandle.h"` | `Mass/ExternalSubsystemTraits.h`, `Mass/EntityElementTypes.h`, `Mass/EntityFragments.h`, `Mass/EntityHandle.h` | `UE_DEPRECATED_HEADER(5.8)` in each shim |
| **Rare:** | | |
| `GetObservedTypeChecked()` | `GetSingleObservedTypeChecked()` | 5.8, `MassObserverProcessor.h` |
| `virtual void Initialize(UObject&)` | `InitializeInternal(UObject&, const TSharedRef<FMassEntityManager>&)` | 5.6, `MassProcessor.h` |
| `ParallelForEachEntityChunk(EntityManager, …)`, `EParallelForMode` | `ParallelForEachEntityChunk(Context, Fn, EParallelExecutionFlags)` | 5.6, `MassEntityQuery.h` |
| `FMassCommandAddTagsInternal`, `FMassCommandAddFragmentsInternal` | `FMassCommandAddElements<T...>` | 5.8, `MassCommands.h` |
| `FMassCommandRemoveTagsInternal`, `FMassCommandRemoveFragmentsInternal` | `FMassCommandRemoveElements<T...>` | 5.8, `MassCommands.h` |
| `FMassEntityManager::Initialize()` | `Initialize(FMassEntityManagerStorageInitParams)` with `FMassEntityManager_InitParams_Concurrent` | 5.8, `MassEntityManager.h` |
| `UMassRepresentationSubsystem::GetOrSpawnActorFromTemplate` | `GetOrRequestSpawnActorFromTemplate` | 5.8, `MassRepresentationSubsystem.h` |
| `FMassLookAtTargetTag` | `FMassLookAtTargetFragment` | 5.6, `MassLookAtFragments.h` |

## Common Mistakes

Each line: symptom, cause, fix. Read the section it names for the reason.

- **No MassEntity plugin to enable:** it is a runtime module. Add it to `Build.cs` (Modules and Build.cs).
- **`FTransformFragment` resolves only through `MassCommonFragments.h`:** that header merely includes it. Include `Mass/EntityFragments.h` and list `MassCore` explicitly.
- **Views are invalid after a change inside `ForEachEntityChunk`:** `EntityManager.AddFragmentToEntity(...)` relocated the entity. Use `Context.Defer().AddFragment<T>(Entity)` (Deferred Commands).
- **The "Modifying requirements before initialization" check trips:** `AddRequirement` was called in the constructor. Declare requirements only in `ConfigureQueries` (FMassEntityQuery).
- **A query silently matches nothing:** it was default-constructed and never registered. Use `MyQuery(*this)`, or call `RegisterQuery(MyQuery)`.
- **A stored `FMassEntityView` is wrong later:** archetype memory moves. Rebuild the view from the handle at each use.
- **A destroyed entity still passes `IsSet()`/`IsValid()`:** they only test the handle. Ask `EntityManager.IsEntityValid(Handle)` (FMassEntityManager).
- **`GetMutableFragmentView<T>()` asserts:** the requirement was declared `ReadOnly`. Match the view to the declared `EMassFragmentAccess`.
- **An observer misses entities created with the fragment:** they raise `CreateEntity`, not `AddElement`. Use `EMassObservedOperationFlags::Add` (UMassObserverProcessor).
- **A parallel processor touches a `UObject`:** run the check list in Thread Safety and Parallel Iteration.

## Verify

Goal: prove on the project's own engine that the change does what was asked. Done when all 3 checks hold, or each one that could not run is reported as "not verified" with its reason.

1. Build the changed target and run its automation tests with `ue-build-verify`. Check: 0 build errors, and exact test counts.
2. For a new processor or observer, write an automation test with `ue-testing-debugging` that creates entities through `FMassEntityManager`, runs the processor, and asserts on the fragment values. Check: the test fails before the change and passes after it.
3. Run Play In Editor (an editor step) with the spawner or config asset that the change uses. Check: the live entity count equals the number the spawner should produce, and the Output Log has no ensure or error from a Mass module. For the live count, log from a temporary processor the sum of `Context.GetNumEntities()` over the chunks of a query that matches the spawned entities, and remove the log afterwards. The expected number starts from `AMassSpawner` `Count`: check the `AMassSpawner` header for a setting that scales it, and report which number you compared with.

**When blocked.** Retry a failing step at most 2 times, each after a real change to the code or the command. Then report to whoever gave you the task: the step, the command, the error text and what you tried. Ask once, with your recommendation; with nobody to ask, record the question in your result and continue with the steps that can still run. A step that cannot run (no engine, no drivable editor, a build broken by code outside the change) is "not verified" with the reason, never passed.

## Related Skills

- `ue-build-verify` - builds the target and runs the automation tests in Verify
- `ue-testing-debugging` - automation test patterns for a processor regression test
- `ue-project-context` - creates `.agents/ue-project-context.md`, which the Context section reads
- `ue-state-trees` - State Tree assets, tasks, evaluators and the Mass State Tree schema
- `ue-ai-navigation` - ZoneGraph, Smart Objects, NavMesh and perception
- `ue-async-threading` - task graph, `ParallelFor` and thread-safety fundamentals
- `ue-actor-component-architecture` - actors and components on the other side of `UMassAgentComponent`
- `ue-cpp-foundations` - `USTRUCT`/`UCLASS` reflection, subsystems, module layout
- `ue-animation-system` - animation for entities promoted to actors or skinned instances
- `ue-procedural-generation` - PCG and ISM authoring that feeds Mass spawning
- `ue-mover` - the Mover plugin: movement modes, layered moves and rollback networking
