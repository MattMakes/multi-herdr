---
name: ue-world-level-streaming
description: "Use when streaming levels in and out, setting up World Partition, or moving between maps. Also use when the user mentions 'level streaming', 'World Partition', 'data layer', 'UDataLayerManager', 'SetDataLayerRuntimeState', 'LoadStreamLevel', 'UnloadStreamLevel', 'ULevelStreamingDynamic', 'LoadLevelInstance', 'ALevelInstance', 'streaming source', 'streaming volume', 'HLOD', 'OpenLevel', 'ServerTravel', 'seamless travel', 'sub-level', 'open world', or 'UWorldSubsystem'. For replication and net relevancy, see ue-networking-replication; for GameMode travel callbacks, see ue-gameplay-framework; for saving world state to disk, see ue-serialization-savegames."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE World & Level Streaming

Goal: pick the streaming model that fits the game's world, write non-deprecated C++ for it, and prove it with the checks in [Done When](#done-when).

Target engine: **UE 5.8**. The signatures, enum values and the [Deprecated: do not use](#deprecated-do-not-use) table were checked against the 5.8 headers. Find the project's engine version first (`EngineAssociation` in the `.uproject`, or the context file below). On any other version the model table and Common Mistakes still hold, but confirm each signature and each deprecation row in that engine's copy of the named header before you use it: a replacement listed here may not exist yet in an older engine. The principle: use the API that the project's own headers do not mark `UE_DEPRECATED`.

This skill covers how a `UWorld` is composed and swapped at runtime: World Partition grids, data layers, HLOD, level instances, classic sub-level streaming, streaming volumes, and map travel. Everything here lives in the `Engine` module (`Engine/Source/Runtime/Engine`), so `Core`, `CoreUObject` and `Engine` in `PublicDependencyModuleNames` is all that is needed. The one exception is the Level Streaming Persistence plugin, which adds the `LevelStreamingPersistence` module.

For end-to-end configurations per game type (open world, hub-and-spoke, procedural, chapter-based, volume-driven, dedicated server), see [streaming patterns](references/streaming-patterns.md).

## Context

Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, Gameplay Ability System and networking setup). If it is missing, do not stop: read the module name (the `MYGAME_API` macro in the examples) from the `Source/` folder and the `.uproject`, check `UWorld::IsPartitionedWorld()` or the map's World Settings for the streaming model, and look for replication code or a net driver setting to decide whether the multiplayer rules apply.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

| Request is about… | Go to |
|---|---|
| Picking between World Partition and sub-levels | [Choosing a Streaming Model](#choosing-a-streaming-model) |
| Grid streaming, streaming sources, blocking loads, CVars | [World Partition Runtime](#world-partition-runtime) |
| Turning content on and off inside a partitioned world | [Data Layers](#data-layers) |
| Reusable level chunks placed in the editor, packed actors | [Level Instances](#level-instances) |
| `LoadStreamLevel`, `ULevelStreaming`, volumes, runtime instancing | [Sub-Level Streaming](#sub-level-streaming) |
| `OpenLevel`, `ServerTravel`, `ClientTravel`, seamless travel | [Level Travel](#level-travel) |
| Distant proxies for streamed-out cells: HLOD (Hierarchical Level of Detail) | [HLOD](#hlod) |
| Keeping actor changes across a streaming cycle | [Level Streaming Persistence](#level-streaming-persistence) |
| Per-world managers, state that must survive travel | [World Subsystems and Cross-Level State](#world-subsystems-and-cross-level-state) |

## Choosing a Streaming Model

| Situation | Use | Why |
|---|---|---|
| One large continuous map | World Partition grid | Automatic spatial cells, no manual sub-level bookkeeping |
| Optional content inside a partitioned map | Data layers | `EDataLayerRuntimeState` toggles without travel |
| The same level asset placed many times in the editor | `ALevelInstance` / `APackedLevelActor` | Edited as a unit, packed into instanced meshes |
| The same level package spawned many times at runtime | `ULevelStreamingDynamic::LoadLevelInstance` | Creates a uniquely named package per instance |
| Discrete hand-authored zones in a non-partitioned map | `ULevelStreaming` sub-levels | Explicit load and visibility control per zone |
| Proximity-driven interiors in a non-partitioned map | `ALevelStreamingVolume` | Camera-position driven, no gameplay code |
| A different map entirely | `OpenLevel` / `ServerTravel` | Tears down and rebuilds the world |

World Partition and sub-level streaming are mutually exclusive on the same persistent level (the map's root level, which never unloads). `UWorld::IsPartitionedWorld()` (`Engine/World.h`) reports which one is in play; `AWorldSettings::GetWorldPartition()` (`GameFramework/WorldSettings.h`) returns the partition object (the `WorldPartition` member is protected).

## World Partition Runtime

`UWorldPartition` (`WorldPartition/WorldPartition.h`) owns the runtime hash that turns actors into cells. `UWorldPartitionSubsystem` is the per-world entry point and is a `UTickableWorldSubsystem`.

```cpp
#include "WorldPartition/WorldPartition.h"
#include "WorldPartition/WorldPartitionSubsystem.h"

UWorldPartitionSubsystem* Subsystem = GetWorld()->GetSubsystem<UWorldPartitionSubsystem>();
if (Subsystem && Subsystem->IsAllStreamingCompleted())
{
    // Every cell has finished loading, adding to or removing from the world.
}

Subsystem->ForEachWorldPartition([](UWorldPartition* Partition)
{
    return Partition->IsStreamingEnabled(); // return false to stop iterating
});
```

`UWorldPartitionRuntimeCell` is the unit the hash produces. Query readiness at an arbitrary point with a query source instead of polling actors:

```cpp
#include "WorldPartition/WorldPartitionRuntimeCell.h"
#include "WorldPartition/WorldPartitionStreamingSource.h"

TArray<FWorldPartitionStreamingQuerySource> QuerySources;
QuerySources.Emplace(TargetLocation); // FVector

const bool bReady = Subsystem->IsStreamingCompleted(
    EWorldPartitionRuntimeCellState::Activated, QuerySources, /*bExactState=*/false);
```

`EWorldPartitionRuntimeCellState` is `Unloaded`, `Loaded`, `Activated` (`WorldPartitionRuntimeCell.h`).

### Streaming sources

Any object can drive streaming by implementing `IWorldPartitionStreamingSourceProvider` (a plain interface struct in `WorldPartitionStreamingSource.h`) and registering it with the subsystem. For the common "this actor pulls cells in" case, add a `UWorldPartitionStreamingSourceComponent` instead - it already implements the provider and registers itself.

The two virtuals to override are `virtual bool GetStreamingSources(TArray<FWorldPartitionStreamingSource>& StreamingSources) const` and `virtual const UObject* GetStreamingSourceOwner() const`. Register in `BeginPlay` with `UWorldPartitionSubsystem::RegisterStreamingSourceProvider(this)` and release in `EndPlay` with `UnregisterStreamingSourceProvider(this)`. A complete actor implementation is in [streaming patterns](references/streaming-patterns.md#custom-streaming-source-provider).

- `EStreamingSourceTargetState`: `Loaded` (in memory, not added to the world) or `Activated`.
- `EStreamingSourcePriority`: `Highest`, `High`, `Normal`, `Low`, `Lowest`, `Default` (equals `Normal`).
- `TargetGrids` plus `EStreamingSourceTargetBehavior` (`Include` / `Exclude`) restrict a source to named runtime grids.
- `bBlockOnSlowLoading` opts the source into the engine's blocking path when streaming falls behind. Leave it false for cosmetic sources.
- `UWorldPartitionSubsystem::GetStreamingSources(const UWorldPartition*, TArray<FWorldPartitionStreamingSource>&)` reads back everything currently registered.

### Runtime CVars

| CVar | Effect |
|---|---|
| `wp.Runtime.EnableServerStreaming` | Server-side cell streaming on dedicated and listen servers |
| `wp.Runtime.EnableServerStreamingOut` | Lets the server stream cells back out |
| `wp.Runtime.BlockOnSlowStreaming` | Blocks the game thread when a blocking source falls behind |
| `wp.Runtime.MaxLoadingStreamingCells` | Caps concurrent cell loads |
| `wp.Runtime.OverrideRuntimeLoadingRange` | Overrides a grid's loading range for testing |
| `wp.Runtime.ToggleDrawRuntimeHash2D` | Draws the cell grid on screen |
| `wp.Runtime.DumpStreamingSources` | Logs every registered streaming source |
| `wp.Runtime.HLOD` | Enables and disables HLOD proxies at runtime |

## Data Layers

Actors reference data layers through `AActor::DataLayerAssets` (`TArray<TSoftObjectPtr<UDataLayerAsset>>`, `GameFramework/Actor.h`). `UDataLayerAsset` is the authored asset, `UDataLayerInstance` is its per-world instance, and `UDataLayerManager` is the runtime accessor, reachable from any object inside a partitioned world.

```cpp
// MyDataLayerController.h
#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "MyDataLayerController.generated.h"

class UDataLayerAsset;

UCLASS()
class MYGAME_API AMyDataLayerController : public AActor
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "MyGame|Streaming")
    void SetDungeonActive(bool bActive);

    UFUNCTION(BlueprintCallable, Category = "MyGame|Streaming")
    bool IsDungeonActivated() const;

protected:
    UPROPERTY(EditAnywhere, Category = "MyGame|Streaming")
    TObjectPtr<const UDataLayerAsset> DungeonLayer;
};
```

```cpp
// MyDataLayerController.cpp
#include "MyDataLayerController.h"
#include "WorldPartition/DataLayer/DataLayerAsset.h"
#include "WorldPartition/DataLayer/DataLayerInstance.h"
#include "WorldPartition/DataLayer/DataLayerManager.h"

void AMyDataLayerController::SetDungeonActive(bool bActive)
{
    UDataLayerManager* Manager = UDataLayerManager::GetDataLayerManager(this);
    if (!Manager || !DungeonLayer)
    {
        return;
    }

    const EDataLayerRuntimeState NewState =
        bActive ? EDataLayerRuntimeState::Activated : EDataLayerRuntimeState::Unloaded;

    Manager->SetDataLayerRuntimeState(DungeonLayer, NewState, /*bInIsRecursive=*/true);
}

bool AMyDataLayerController::IsDungeonActivated() const
{
    UDataLayerManager* Manager = UDataLayerManager::GetDataLayerManager(this);
    if (!Manager || !DungeonLayer)
    {
        return false;
    }

    const UDataLayerInstance* Instance = Manager->GetDataLayerInstanceFromAsset(DungeonLayer);
    return Instance && Manager->GetDataLayerInstanceRuntimeState(Instance) == EDataLayerRuntimeState::Activated;
}
```

`EDataLayerRuntimeState` (`DataLayerInstance.h`): `Unloaded`, `Loaded` (in memory but not visible), `Activated` (loaded and visible). For the "off" state, default to `Unloaded` as above, which frees the memory; choose `Loaded` to keep content warm for a fast return.

Other manager entry points are in [streaming patterns](references/streaming-patterns.md#full-api-lists). To sweep every instance:

```cpp
Manager->ForEachDataLayerInstance([](UDataLayerInstance* Instance)
{
    return Instance->IsRuntime(); // return false to stop early
});
```

**Authority:** a layer's load filter is its setting for which side loads it: none, client only or server only (look for it in the data layer's details in the project's editor). A runtime data layer with no load filter only responds to state changes made on the server, and the resulting state replicates. Client-only layers must be changed on the client, server-only layers on the server. The old world-subsystem accessor still exists as a deprecated shim - see [Deprecated: do not use](#deprecated-do-not-use); route everything through `UDataLayerManager`.

## Level Instances

`ALevelInstance` (`LevelInstance/LevelInstanceActor.h`) places a `.umap` as a reusable chunk and implements `ILevelInstanceInterface`. `ULevelInstanceSubsystem` is the `UWorldSubsystem` that tracks them.

```cpp
#include "Engine/World.h"
#include "LevelInstance/LevelInstanceActor.h"
#include "LevelInstance/LevelInstanceSubsystem.h"

void AMyLevelInstanceDriver::ShowRoom(ALevelInstance* RoomInstance)
{
    if (!RoomInstance)
    {
        return;
    }

    RoomInstance->LoadLevelInstance(); // queued; loads on the subsystem's next streaming update, so IsLoaded() is false this frame

    ULevelInstanceSubsystem* Subsystem = GetWorld()->GetSubsystem<ULevelInstanceSubsystem>();
    if (Subsystem && Subsystem->IsLoaded(RoomInstance))
    {
        Subsystem->ForEachActorInLevelInstance(RoomInstance, [](AActor* LevelActor)
        {
            LevelActor->SetActorTickEnabled(true);
            return true;
        });
    }
}
```

- More runtime members of `ILevelInstanceInterface` and `ULevelInstanceSubsystem`: [streaming patterns](references/streaming-patterns.md#full-api-lists).
- `ELevelInstanceRuntimeBehavior` (`LevelInstanceTypes.h`) picks how the instance reaches the runtime: `Partitioned` (actors move into the main partition grid; shown as "Embedded") or `LevelStreaming` (its own streaming level; shown as "Standalone").
- `APackedLevelActor` (`PackedLevelActor/PackedLevelActor.h`) derives from `ALevelInstance` and bakes its static meshes into instanced-mesh components. It reports `ELevelInstanceRuntimeBehavior::None` and loads no level at runtime.

## Sub-Level Streaming

### ULevelStreaming state

`ELevelStreamingState` (`Engine/LevelStreaming.h`) is `Removed`, `Unloaded`, `FailedToLoad`, `Loading`, `LoadedNotVisible`, `MakingVisible`, `LoadedVisible`, `MakingInvisible`. Read it with `GetLevelStreamingState()`. The requested side is `ELevelStreamingTargetState` (`Unloaded`, `UnloadedAndRemoved`, `LoadedNotVisible`, `LoadedVisible`).

```cpp
#include "Engine/LevelStreaming.h"
#include "Kismet/GameplayStatics.h"

ULevelStreaming* Streaming = UGameplayStatics::GetStreamingLevel(this, FName("/Game/Levels/L_Zone_A"));
if (Streaming)
{
    Streaming->SetShouldBeLoaded(true);
    Streaming->SetShouldBeVisible(true);

    const bool bReady = Streaming->IsLevelLoaded() && Streaming->IsLevelVisible();
    ULevel* Loaded = Streaming->GetLoadedLevel();
}
```

Four `BlueprintAssignable` delegates, all with no parameters: `OnLevelLoaded`, `OnLevelUnloaded`, `OnLevelShown`, `OnLevelHidden`. Bind with `AddDynamic` to a no-argument `UFUNCTION()`.

Use `SetIsRequestingUnloadAndRemoval(true)` to drop the streaming level object entirely. Never mutate `UWorld::StreamingLevels` directly - use `AddStreamingLevel`, `AddStreamingLevels`, `RemoveStreamingLevel`, `RemoveStreamingLevels` and `UpdateStreamingLevelShouldBeConsidered` (`Engine/World.h`), which maintain `StreamingLevelsToConsider`.

### Latent load and unload

`UGameplayStatics::LoadStreamLevel(const UObject* WorldContextObject, FName LevelName, bool bMakeVisibleAfterLoad, bool bShouldBlockOnLoad, FLatentActionInfo LatentInfo)` and `UnloadStreamLevel(const UObject* WorldContextObject, FName LevelName, FLatentActionInfo LatentInfo, bool bShouldBlockOnUnload)` resume through `FLatentActionInfo::ExecutionFunction`, which is resolved **by name through the reflection system**. The callback therefore has to be a `UFUNCTION()` declared inside a class body in a header.

```cpp
// MyStreamingActor.h
#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "MyStreamingActor.generated.h"

UCLASS()
class MYGAME_API AMyStreamingActor : public AActor
{
    GENERATED_BODY()

public:
    void StreamInRoom(FName LevelName);
    void StreamOutRoom(FName LevelName);

    // UFUNCTION on the declaration is mandatory: FLatentActionInfo::ExecutionFunction
    // is looked up by name on CallbackTarget's UClass.
    UFUNCTION()
    void OnRoomLoaded();

    UFUNCTION()
    void OnRoomUnloaded();

protected:
    bool bRoomReady = false;
};
```

```cpp
// MyStreamingActor.cpp
#include "MyStreamingActor.h"
#include "Engine/LatentActionManager.h"
#include "Kismet/GameplayStatics.h"

void AMyStreamingActor::StreamInRoom(FName LevelName)
{
    FLatentActionInfo LatentInfo;
    LatentInfo.CallbackTarget = this;
    LatentInfo.ExecutionFunction = FName("OnRoomLoaded");
    LatentInfo.Linkage = 0;
    LatentInfo.UUID = 1; // unique per pending latent action on this object

    UGameplayStatics::LoadStreamLevel(this, LevelName,
        /*bMakeVisibleAfterLoad=*/true, /*bShouldBlockOnLoad=*/false, LatentInfo);
}

void AMyStreamingActor::StreamOutRoom(FName LevelName)
{
    FLatentActionInfo LatentInfo;
    LatentInfo.CallbackTarget = this;
    LatentInfo.ExecutionFunction = FName("OnRoomUnloaded");
    LatentInfo.Linkage = 0;
    LatentInfo.UUID = 2;

    UGameplayStatics::UnloadStreamLevel(this, LevelName, LatentInfo, /*bShouldBlockOnUnload=*/false);
}

void AMyStreamingActor::OnRoomLoaded()
{
    bRoomReady = true;
}

void AMyStreamingActor::OnRoomUnloaded()
{
    bRoomReady = false;
}
```

`LoadStreamLevelBySoftObjectPtr` and `UnloadStreamLevelBySoftObjectPtr` take a `TSoftObjectPtr<UWorld>` in place of the `FName` and are the packaging-safe form. `UGameplayStatics::FlushLevelStreaming(const UObject*)` blocks until pending work completes; `UWorld::FlushLevelStreaming(EFlushLevelStreamingType)` gives finer control (`None`, `Full`, `Visibility`).

### Runtime level instancing

`ULevelStreamingDynamic` loads one package repeatedly at different transforms. Prefer the params-struct overload, because the by-name overload cannot express a full `FTransform`.

```cpp
#include "Engine/LevelStreamingDynamic.h"
#include "Engine/World.h"

ULevelStreamingDynamic* AMyDungeonGenerator::SpawnRoom(const FTransform& RoomTransform, const FString& InstanceName)
{
    ULevelStreamingDynamic::FLoadLevelInstanceParams Params(
        GetWorld(), TEXT("/Game/Levels/L_Room_Corridor"), RoomTransform);

    Params.OptionalLevelNameOverride = &InstanceName; // identical on server and clients
    Params.bInitiallyVisible = true;

    bool bSuccess = false;
    ULevelStreamingDynamic* Level = ULevelStreamingDynamic::LoadLevelInstance(Params, bSuccess);
    return bSuccess ? Level : nullptr;
}
```

Tear an instance down with `SetShouldBeVisible(false)`, `SetShouldBeLoaded(false)`, then `SetIsRequestingUnloadAndRemoval(true)`. A generator that tracks its instances and binds `OnLevelShown` is in [streaming patterns](references/streaming-patterns.md#pattern-3-procedural-and-instanced-level-streaming).

All `FLoadLevelInstanceParams` members and the Blueprint overloads: [streaming patterns](references/streaming-patterns.md#full-api-lists).

### Streaming volumes

`ALevelStreamingVolume` drives sub-levels from camera position. `EStreamingVolumeUsage` values: `SVB_Loading` (load, stay invisible), `SVB_LoadingAndVisibility` (the common case), `SVB_VisibilityBlockingOnLoad`, `SVB_BlockingOnLoad`, `SVB_LoadingNotVisible`. Set `StreamingUsage` on the volume; `StreamingLevelNames` lists what it affects and a streaming level's `EditorStreamingVolumes` array is the editor-side link. Set `ULevelStreaming::bDisableDistanceStreaming = true` to take a level off volume control, and `MinTimeBetweenVolumeUnloadRequests` to damp flicker at volume boundaries. Streaming volumes do nothing in a partitioned world.

## Level Travel

| Call | Header | Effect |
|---|---|---|
| `UGameplayStatics::OpenLevel(const UObject*, FName LevelName, bool bAbsolute, FString Options)` | `Kismet/GameplayStatics.h` | Tears down the world; clients disconnect |
| `UGameplayStatics::OpenLevelBySoftObjectPtr(const UObject*, TSoftObjectPtr<UWorld>, bool, FString)` | `Kismet/GameplayStatics.h` | Same, packaging-safe reference |
| `UWorld::ServerTravel(const FString& InURL, bool bAbsolute, bool bShouldSkipGameNotify)` | `Engine/World.h` | Server moves, clients follow |
| `APlayerController::ClientTravel(const FString& URL, ETravelType, bool bSeamless, FGuid)` | `GameFramework/PlayerController.h` | Client-initiated; `TRAVEL_Absolute`, `TRAVEL_Partial`, `TRAVEL_Relative` |
| `UWorld::SeamlessTravel(const FString& InURL, bool bAbsolute)` | `Engine/World.h` | Background transition, connections kept |
| `UGameplayStatics::GetCurrentLevelName(const UObject*, bool bRemovePrefixString)` | `Kismet/GameplayStatics.h` | Current map name |

### Seamless travel

1. Set `bUseSeamlessTravel = true` in the GameMode constructor. It is already a `UPROPERTY` on `AGameModeBase` (`GameModeBase.h`) - do not redeclare it.
2. Optional: set a transition map when the player should see a scene during the transition. Without one the engine transitions through an empty dummy world. In PIE (Play In Editor), seamless travel falls back to hard travel unless `net.AllowPIESeamlessTravel=1`. The ini setting is in the worked example of step 3.
3. Override the persistence hooks on the GameMode and call `Super::` in each. Signatures as declared in `GameFramework/GameModeBase.h` in 5.8: `GetSeamlessTravelActorList(bool bToTransition, TArray<AActor*>& ActorList)`, `PostSeamlessTravel()`, `HandleSeamlessTravelPlayer(AController*& C)`. `GetSeamlessTravelActorList` is called for both legs (to the transition map, then to the destination): add each actor you carry on both. The worked GameMode is in [streaming patterns](references/streaming-patterns.md#pattern-4-linear-chapter-structure).

The `APlayerController` and `APlayerState` counterparts and the midpoint controls on `UWorld`: [streaming patterns](references/streaming-patterns.md#full-api-lists).

Replication behaviour across travel (channel teardown, actor re-creation, net relevancy) belongs to `ue-networking-replication`; `UNetDriver::NotifyActorLevelUnloaded(AActor*)` is the hook it uses when a streamed level goes away.

## HLOD

HLOD (Hierarchical Level of Detail) produces stand-in proxies for cells that are streamed out. `UHLODLayer` (`WorldPartition/HLOD/HLODLayer.h`) configures a tier; grid placement comes from the runtime partition's settings rather than the layer. The build-side types (hash, rebuild policy, placeholder actor), which a streaming task rarely touches: [streaming patterns](references/streaming-patterns.md#full-api-lists).

At runtime, `UWorldPartitionHLODRuntimeSubsystem` (a `UWorldSubsystem`) tracks proxies as `IWorldPartitionHLODObject`, not as actors: `RegisterHLODObject`, `UnregisterHLODObject`, `GetHLODObjectsForCell(const UWorldPartitionRuntimeCell*)`, `OnHLODObjectRegisteredEvent()`, `OnHLODObjectUnregisteredEvent()`, `IsHLODEnabled()`, `IsWarmupEnabled()`. `AWorldPartitionHLOD` and `AWorldPartitionCustomHLOD` (`WorldPartition/HLOD/CustomHLODActor.h`) both implement that interface.

Build HLODs before shipping. Without them, everything past the loading range is simply absent.

## Level Streaming Persistence

The Level Streaming Persistence plugin (Experimental in 5.8) keeps property values, destroyed-actor records and respawn data attached to streaming levels, so a level that streams out and back in returns changed. Add the `LevelStreamingPersistence` module to `Build.cs`.

`ULevelStreamingPersistenceManager` is a `UWorldSubsystem`. Blueprint-callable: `SerializeTo(TArray<uint8>& OutPayload, bool bForceUpdate)`, `InitializeFrom(const TArray<uint8>& InPayload)`, `EjectPlacedActor(AActor*)`, `RecreateActorInLevel(AActor*, ULevel* NewOwningLevel)`, `RecreateActorInPersistentLevel(AActor*)`. Templated accessors `SetPropertyValue`, `TrySetPropertyValue` and `GetPropertyValue` read and write individual persisted properties by object path and property name. Which properties persist is declared in `ULevelStreamingPersistenceSettings`, a `UDeveloperSettings` with config `Engine`.

Call `InitializeFrom` once per map and early - from a custom `UWorldSubsystem::Initialize` - so values land before actors begin play. The payload it produces is what a `USaveGame` stores; see `ue-serialization-savegames`.

## World Subsystems and Cross-Level State

`UWorldSubsystem` (`Subsystems/WorldSubsystem.h`) is created once per `UWorld` and dies with it, including on travel - the right home for a streaming manager or zone tracker. The full subsystem type table lives in `ue-cpp-foundations`.

The overridable hooks are listed in [streaming patterns](references/streaming-patterns.md#full-api-lists). Reach the subsystem with `GetWorld()->GetSubsystem<UMyStreamingManager>()`. A worked zone-manager subsystem is in [streaming patterns](references/streaming-patterns.md#pattern-2-hub-and-spoke-with-manual-sub-level-streaming).

For per-frame work derive from `UTickableWorldSubsystem` and implement `Tick(float DeltaTime)` plus `GetStatId() const` (pure virtual). Its `Initialize` and `Deinitialize` overrides are what arm and disarm ticking, so always call `Super::` in both.

| Mechanism | Lifetime | Use for |
|---|---|---|
| `UGameInstance` | Whole application session | Cross-map player and session data |
| `UGameInstanceSubsystem` | Whole application session | Services that outlive every world |
| Seamless travel actor list | Transition only | Actors that physically cross |
| `UWorldSubsystem` | One world | World-scoped caches; push to `UGameInstance` before travel |
| `USaveGame` | Disk | Progression - see `ue-serialization-savegames` |

## Deprecated: do not use

Rows as of 5.8; on another engine version apply the rule at the top. HLOD build-side rows: [streaming patterns](references/streaming-patterns.md#full-api-lists).

| Do not emit | Use in 5.8 | Source |
|---|---|---|
| `AActor::DataLayers`, `FActorDataLayer` | `AActor::DataLayerAssets` | `UE_DEPRECATED(5.8)` in `GameFramework/Actor.h` |
| `UDataLayerSubsystem` | `UDataLayerManager` | `UE_DEPRECATED(5.3)` in `WorldPartition/DataLayer/DataLayerSubsystem.h` |
| `AWorldDataLayers::OverwriteDataLayerRuntimeStates` | `UDataLayerManager::SetDataLayerRuntimeState` | `UE_DEPRECATED(5.8)` in `WorldPartition/DataLayer/WorldDataLayers.h` |
| `UDataLayerInstance::GetDataLayerFName` | `UObject::GetFName` | `UE_DEPRECATED(5.8)` in `WorldPartition/DataLayer/DataLayerInstance.h` |
| `UDataLayerManager::GetDataLayerInstanceNames` outside the editor | Pass asset or instance pointers at runtime | `UE_DEPRECATED(5.8)` in `WorldPartition/DataLayer/DataLayerManager.h` |
| `ULevelStreaming::ECurrentState`, `GetCurrentState()` | `ELevelStreamingState`, `GetLevelStreamingState()` | `UE_DEPRECATED(5.2)` in `Engine/LevelStreaming.h` |
| `UWorldPartitionLevelStreamingDynamic::LoadInEditor` / `UnloadFromEditor` | No supported replacement | `UE_DEPRECATED(5.7)` in `WorldPartition/WorldPartitionLevelStreamingDynamic.h` |
| `UHLODLayer::GetCellSize` / `GetLoadingRange` / `IsSpatiallyLoaded` | Runtime partition settings | `UE_DEPRECATED(5.7)` in `WorldPartition/HLOD/HLODLayer.h` |
| `UWorldPartitionHLODRuntimeSubsystem::RegisterHLODActor` / `GetHLODActorsForCell` / `GetNumOutdatedHLODActors` | `RegisterHLODObject` / `GetHLODObjectsForCell` / `GetNumOutdatedHLODObjects` | `UE_DEPRECATED(5.6)` in `WorldPartition/HLOD/HLODRuntimeSubsystem.h` |
| `UWorldPartitionStreamingSourceComponent::TargetGrid` / `TargetHLODLayers` | `TargetGrids` with `TargetBehavior` | `DeprecatedProperty` in `Components/WorldPartitionStreamingSourceComponent.h` |

## Common Mistakes

**`UFUNCTION()` above an out-of-line definition.** A latent callback written as `UFUNCTION() void AMyActor::OnRoomLoaded() {}` in a `.cpp` is invisible to UHT (Unreal Header Tool, which generates the reflection data), so `FLatentActionInfo::ExecutionFunction` never resolves and the continuation silently never fires. Declare it inside the class body in the header.

**Reusing one `FLatentActionInfo::UUID`.** Two pending actions on the same `CallbackTarget` that share a UUID collide and one is dropped. Give each call site its own constant.

**Blocking loads outside a loading screen.** `bShouldBlockOnLoad = true`, `FlushLevelStreaming` and `wp.Runtime.BlockOnSlowStreaming` all stall the game thread. On a server they stall every client.

**Setting data-layer state on the client.** A runtime data layer with no load filter only responds on the server; the state then replicates. Client-side calls appear to do nothing.

**Mismatched dynamic level names in multiplayer.** `ULevelStreamingDynamic::LoadLevelInstance` generates a unique package name per process. Without `OptionalLevelNameOverride` set to the same string on server and clients, the instances are different packages and nothing lines up.

**Hard references across level boundaries.** Unloading marks every object in the level package as garbage, so a `UPROPERTY()` pointer from a persistent actor into a streamed level is nulled (a non-`UPROPERTY` raw pointer dangles) and does not re-point when the level streams back in. Use `TSoftObjectPtr` or `TWeakObjectPtr` across boundaries.

**Expecting streaming volumes to work in World Partition.** They do not. Use data layers or a streaming source instead.

**Assuming the dedicated server streams like a client.** Server cell streaming is off unless enabled, and its sources are the ones you register. Check `UWorldPartition::IsServerStreamingEnabled()` before debugging "missing" actors on the server.

**Mutating `UWorld::StreamingLevels` directly.** It bypasses `StreamingLevelsToConsider`, so the level is never evaluated. Use the `AddStreamingLevel` / `RemoveStreamingLevel` family.

**Skipping `Super::Initialize` / `Super::Deinitialize` in a `UTickableWorldSubsystem`.** Those calls are what enable and disable ticking.

## Done When

Run the checks for each area you touched, in this order.

1. The module compiles and uses no API that the project's headers mark `UE_DEPRECATED`.
2. World Partition: `IsStreamingCompleted` returns true for the target location, and `wp.Runtime.DumpStreamingSources` lists every source you registered.
3. Sub-levels and dynamic instances: `GetLevelStreamingState()` reaches `ELevelStreamingState::LoadedVisible` after a load, and each latent callback or `OnLevelShown` handler fires.
4. Data layers: the state change is made on the side the load filter allows, and `GetDataLayerInstanceRuntimeState` returns the new state there; for a layer with no load filter, also on a client.
5. Multiplayer: on a dedicated server `UWorldPartition::IsServerStreamingEnabled()` returns what the design expects, and each dynamic level instance has the same name on server and clients.
6. Travel: players arrive in the destination map, and with seamless travel every actor you added to the actor list exists there (in PIE only with `net.AllowPIESeamlessTravel=1`).

When a check fails, match the symptom against Common Mistakes, fix and re-run. After 2 failed fixes of the same check, stop and report the check, its output and what you tried to whoever gave you the task. If you cannot compile or run the project (no engine or editor), say so in your result and list each check you did not run.

## Related Skills

- `ue-cpp-foundations` - the full subsystem type table, `TObjectPtr`, `TSoftObjectPtr`, GC and object lifetime rules.
- `ue-networking-replication` - replication across travel, net relevancy, `DOREPLIFETIME`, dedicated-server authority.
- `ue-gameplay-framework` - GameMode and GameState travel callbacks, login flow, `UGameInstance` role.
- `ue-data-assets-tables` - `UDataAsset` (the base of `UDataLayerAsset`), async asset loading, Asset Manager.
- `ue-procedural-generation` - PCG (Procedural Content Generation) driven content that populates partitioned levels.
- `ue-serialization-savegames` - `USaveGame`, writing the Level Streaming Persistence payload to disk.
- `ue-actor-component-architecture` - component design for streaming-source actors and world managers.
- `ue-game-features` - Game Feature plugins whose `UGameFeatureAction_AddWorldPartitionContent` action adds World Partition content when the feature activates.
- `ue-sequencer-cinematics` - cutscenes that need their levels streamed in before playback, and Data Layer state during a Movie Render Graph render.
