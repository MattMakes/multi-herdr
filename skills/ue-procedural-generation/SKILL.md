---
name: ue-procedural-generation
description: "Use when generating world content or geometry procedurally in Unreal Engine: PCG graphs, custom PCG nodes in C++, runtime mesh building, instancing and seeded noise. Also use when the user mentions 'PCG', 'UPCGComponent', 'UPCGSettings', 'IPCGElement', 'UPCGBasePointData', 'surface sampler', 'static mesh spawner', 'runtime generation', 'CreateMeshSection', 'UProceduralMeshComponent', 'UDynamicMeshComponent', 'Geometry Script', 'AddInstance', 'HISM', 'spline mesh', 'PerlinNoise', 'FRandomStream', 'scatter foliage' or 'marching cubes'. For collision on generated geometry, see ue-physics-collision; for instance materials, see ue-materials-rendering; for background work, see ue-async-threading; for World Partition and HLOD, see ue-world-level-streaming; for crowds, see ue-mass-entity; for generation tables, see ue-data-assets-tables; for component lifecycle, see ue-actor-component-architecture."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Procedural Generation

Goal: C++ that generates the same content from the same seed, within the frame budget, with the project's own engine APIs.

Written against **UE 5.8**; the installed headers are the authority. Principles that hold across versions (the APIs below are their 5.8 form):

- Reach points through the abstract point data and value ranges, not a concrete array.
- Derive all randomness from one seed.
- Batch mutations, refresh once.
- Compute off the game thread, apply on it.
- A node with side effects is not cacheable.

If the project's engine version (see the `.uproject`) is not 5.8, or a symbol here is missing or does not compile, open the installed header named here, search it for the symbol and for `UE_DEPRECATED`, and follow the principle, not the signature.

## Done when

- The module builds with the dependencies added here (build with the `ue-build-verify` skill, if available).
- Generation runs and produces output.
- The same seed gives the same result on two runs.
- Networked work: a client shows the same result as the server.
- The diff holds nothing from the "Deprecated" table or "Common Mistakes".

Name each check you could not run, and why; never report it as passed.

## Context

Read `.agents/ue-project-context.md` if it exists (the `ue-project-context` skill writes it: engine version, module names, conventions, enabled plugins, networking setup). Do not stop if it is missing.

Pick the approach first. A request names an outcome ("a forest", "caves"), not a technique: the [performance reference](references/procedural-mesh-patterns.md#performance-reference) maps scenarios to techniques. Its rows are starting points: you decide the technique and the look within the request, and say why when you depart from the table.

Then identify the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue.

| Request is about… | Go to |
|---|---|
| Enabling PCG, module/plugin wiring | [PCG setup](#pcg-setup) |
| Driving generation from an actor, runtime generation, partitioning | [PCG component and runtime generation](#pcg-component-and-runtime-generation) |
| Reading/writing points inside a graph | [Point data](#point-data) |
| Writing a new PCG node in C++ | [Custom PCG node in C++](#custom-pcg-node-in-c) |
| Which node does X, pin labels, node settings fields, metadata attributes, GPU nodes | [PCG node reference](references/pcg-node-reference.md) |
| Building triangles at runtime | [ProceduralMeshComponent](#proceduralmeshcomponent) |
| Boolean ops, primitives, baking to a static mesh | [Dynamic Mesh and Geometry Script](#dynamic-mesh-and-geometry-script) |
| Thousands of repeated meshes | [Instanced static meshes](#instanced-static-meshes) |
| Roads, rivers, fences, cables | [Splines](#splines) |
| Heightfields, scatter, reproducible results | [Noise and deterministic random](#noise-and-deterministic-random) |
| Fractal noise, marching cubes, BSP dungeons, L-systems, WFC, Poisson disc | [Procedural mesh patterns](references/procedural-mesh-patterns.md) |

When blocked:

- A required plugin or module is not enabled: add it (each section shows its Build.cs line) and say so in your result.
- The task needs at runtime something marked editor-only here: stop and report the limit to whoever gave you the task; name a runtime option only if this skill or the installed header shows one.
- The same build or generation error survives 2 fix attempts: stop and report the error text, what you tried and the engine version.

## PCG setup

```csharp
// MyGame.Build.cs
PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "PCG" });
```

Plugin `PCG` (`Engine/Plugins/PCG`) is enabled by default. In `MyGame.uproject` under `"Plugins"`, only needed if the project disabled it:

```json
{ "Name": "PCG", "Enabled": true }
```

| Class | Header | Role |
|---|---|---|
| `UPCGComponent` | `PCGComponent.h` | Actor component that owns a graph and drives generation |
| `UPCGGraph` | `PCGGraph.h` | Graph asset: nodes, edges, `UserParameters` |
| `UPCGGraphInstance` | `PCGGraph.h` | Graph instance with per-instance parameter overrides |
| `UPCGGraphInterface` | `PCGGraph.h` | Common base of graph and graph instance |
| `UPCGSettings` | `PCGSettings.h` | Node settings base class |
| `IPCGElement` | `PCGElement.h` | The executable half of a node |
| `FPCGContext` | `PCGContext.h` | Per-execution state: `InputData`, `OutputData`, `Node`, `ExecutionSource` |
| `UPCGBasePointData` | `Data/PCGBasePointData.h` | Abstract point collection |
| `UPCGPointArrayData` | `Data/PCGPointArrayData.h` | Structure-of-arrays point data |
| `UPCGSubsystem` | `Subsystems/PCGSubsystem.h` | Scheduling, partitioning, runtime generation |
| `APCGVolume` | `PCGVolume.h` | Volume actor carrying a `UPCGComponent` |

## PCG component and runtime generation

```cpp
#include "PCGComponent.h"
#include "PCGGraph.h"

void AMyGenerator::StartGeneration(UPCGGraphInterface* Graph, int32 InSeed)
{
    UPCGComponent* PCG = FindComponentByClass<UPCGComponent>();
    if (!PCG)
    {
        return;
    }

    PCG->Seed = InSeed;
    PCG->bActivated = true;
    PCG->SetGraph(Graph);      // NetMulticast, Reliable
    PCG->Generate(/*bForce=*/true);  // NetMulticast, Reliable
}
```

| Call | Replication | Use for |
|---|---|---|
| `Generate(bool bForce)` / `Cleanup(bool bRemoveComponents)` | `NetMulticast, Reliable` | Server-driven generation that must appear on clients |
| `GenerateLocal(bool bForce)` / `CleanupLocal(bool bRemoveComponents)` | none | Client-side or single-player generation |
| `NotifyPropertiesChangedFromBlueprint()` | none | Mark dirty and conditionally regenerate after editing exposed properties |
| `CancelGeneration()` | none | Abort an in-flight generation |
| `GetGeneratedGraphOutput()` | none | Read back the `FPCGDataCollection` the graph produced |

`EPCGComponentGenerationTrigger` (`PCGComponent.h`): `GenerateOnLoad`, `GenerateOnDemand`, `GenerateAtRuntime`.

Partitioning and runtime generation:

- `SetIsPartitioned(bool)` / `IsPartitioned()` back the `bIsComponentPartitioned` property; partitioned components dispatch work to local components on a grid.
- `GenerateAtRuntime` hands the component to the runtime-gen scheduler. Tune it with `SchedulingPolicyClass` / `SchedulingPolicy` (`UPCGSchedulingPolicyBase`) and `bOverrideGenerationRadii` + `GenerationRadii` (`FPCGRuntimeGenerationRadii`).
- Scheduler CVars, each prefixed `pcg.RuntimeGeneration.`: `Enable`, `NumGeneratingComponents`, `GlobalRadiusMultiplier`, `EnablePooling`, `BasePoolSize`, `FramesBeforeFirstGenerate`, `EnableChangeDetection`, `EnableDebugging`.
- `UPCGSubsystem::GetSubsystemForCurrentWorld()` returns the subsystem; `RefreshAllComponentsFiltered(Filter, ChangeType)` forces a refresh of a subset (`WITH_EDITOR` only, `Subsystems/PCGSubsystem.h`).

Hierarchical generation lives on `UPCGGraph` (`bUseHierarchicalGeneration`): see [hierarchical generation](references/pcg-node-reference.md#hierarchical-generation).

Graph parameters are an `FInstancedPropertyBag UserParameters` on `UPCGGraph`, read and written through `UPCGGraphInterface` with `GetGraphParameter<T>` and `SetGraphParameter<T>`: see [graph parameters](references/pcg-node-reference.md#graph-parameters).

## Point data

Point collections are `UPCGBasePointData`. `UPCGPointArrayData` is the structure-of-arrays implementation; `UPCGPointData` is the array-of-`FPCGPoint` implementation kept for compatibility. Allocate through the context, `FPCGContext::NewPointData_AnyThread(Context)`, so the project-configured class is used.

Read and write through value ranges (`FConstPCGPointValueRanges` and `FPCGPointValueRanges`, `Data/PCGBasePointData.h`), never `GetPoints()`/`GetMutablePoints()`. Size the output with `SetNumPoints`, then `AllocateProperties` for every property you write, then `CopyUnallocatedPropertiesFrom` the input. The [jitter node](#custom-pcg-node-in-c) below shows each call.

Other data types: `UPCGSpatialData` (base), `UPCGSplineData`, `UPCGLandscapeData`, `UPCGVolumeData`, `UPCGTextureData`, `UPCGPrimitiveData`, `UPCGDynamicMeshData`, and `UPCGParamData` for attribute sets. `UPCGSpatialData::ToBasePointData(FPCGContext*, const FBox&)` discretizes any spatial data into points.

## Custom PCG node in C++

A node is a `UPCGSettings` subclass plus an `IPCGElement`. Settings hold data; the element is const and stateless and reads everything from `FPCGContext`.

```cpp
// MyPCGJitter.h
#pragma once

#include "PCGElement.h"
#include "PCGSettings.h"
#include "MyPCGJitter.generated.h"

UCLASS(BlueprintType, ClassGroup = (Procedural))
class MYGAME_API UMyPCGJitterSettings : public UPCGSettings
{
    GENERATED_BODY()

public:
#if WITH_EDITOR
    virtual FName GetDefaultNodeName() const override { return FName(TEXT("MyJitter")); }
    virtual FText GetDefaultNodeTitle() const override { return NSLOCTEXT("MyPCGJitter", "NodeTitle", "My Jitter"); }
    virtual EPCGSettingsType GetType() const override { return EPCGSettingsType::PointOps; }
#endif

    UPROPERTY(BlueprintReadWrite, EditAnywhere, Category = Settings, meta = (PCG_Overridable))
    double JitterRadius = 100.0;

protected:
    virtual TArray<FPCGPinProperties> InputPinProperties() const override { return Super::DefaultPointInputPinProperties(); }
    virtual TArray<FPCGPinProperties> OutputPinProperties() const override { return Super::DefaultPointOutputPinProperties(); }
    virtual FPCGElementPtr CreateElement() const override;
};

class FMyPCGJitterElement : public IPCGElement
{
protected:
    virtual bool ExecuteInternal(FPCGContext* Context) const override;
    virtual bool IsCacheable(const UPCGSettings* InSettings) const override { return true; }
    virtual bool CanExecuteOnlyOnMainThread(FPCGContext* Context) const override { return false; }
    virtual bool SupportsBasePointDataInputs(FPCGContext* InContext) const override { return true; }
    virtual EPCGElementExecutionLoopMode ExecutionLoopMode(const UPCGSettings* Settings) const override { return EPCGElementExecutionLoopMode::SinglePrimaryPin; }
};
```

```cpp
// MyPCGJitter.cpp
#include "MyPCGJitter.h"

#include "PCGContext.h"
#include "Data/PCGBasePointData.h"
#include "Data/PCGSpatialData.h"
#include "Math/RandomStream.h"

FPCGElementPtr UMyPCGJitterSettings::CreateElement() const
{
    return MakeShared<FMyPCGJitterElement>();
}

bool FMyPCGJitterElement::ExecuteInternal(FPCGContext* Context) const
{
    const UMyPCGJitterSettings* Settings = Context->GetInputSettings<UMyPCGJitterSettings>();
    check(Settings);

    const double JitterRadius = Settings->JitterRadius;
    const TArray<FPCGTaggedData> Inputs = Context->InputData.GetInputsByPin(PCGPinConstants::DefaultInputLabel);
    TArray<FPCGTaggedData>& Outputs = Context->OutputData.TaggedData;

    for (const FPCGTaggedData& Input : Inputs)
    {
        const UPCGSpatialData* SpatialData = Cast<UPCGSpatialData>(Input.Data);
        if (!SpatialData)
        {
            continue;
        }

        const UPCGBasePointData* InputPoints = SpatialData->ToBasePointData(Context);
        if (!InputPoints)
        {
            continue;
        }

        UPCGBasePointData* OutputPoints = FPCGContext::NewPointData_AnyThread(Context);
        OutputPoints->InitializeFromDataWithParams(FPCGInitializeFromDataParams(InputPoints));
        OutputPoints->SetNumPoints(InputPoints->GetNumPoints(), /*bInitializeValues=*/false);
        OutputPoints->AllocateProperties(InputPoints->GetAllocatedProperties() | EPCGPointNativeProperties::Transform);
        OutputPoints->CopyUnallocatedPropertiesFrom(InputPoints);

        const FConstPCGPointValueRanges ReadRanges(InputPoints);
        FPCGPointValueRanges WriteRanges(OutputPoints, /*bAllocate=*/false);

        for (int32 Index = 0; Index < InputPoints->GetNumPoints(); ++Index)
        {
            WriteRanges.SetFromValueRanges(Index, ReadRanges, Index);

            const FRandomStream Stream(ReadRanges.SeedRange[Index]);
            FTransform Jittered = ReadRanges.TransformRange[Index];
            Jittered.AddToTranslation(Stream.VRand() * (Stream.FRand() * JitterRadius));
            WriteRanges.TransformRange[Index] = Jittered;
        }

        FPCGTaggedData& Output = Outputs.Add_GetRef(Input);
        Output.Data = OutputPoints;
    }

    return true;
}
```

Rules that fall out of the headers:

- `SupportsBasePointDataInputs` returning `false` (the default) makes PCG convert every input to `UPCGPointData` before your element runs. Return `true` and use value ranges.
- `IsCacheable` must return `false` if the node spawns actors or components, or reads untracked data.
- `CanExecuteOnlyOnMainThread` returning `true` serializes the node onto the game thread; keep it `false` unless you touch `UWorld` or components.
- Long loops belong in `FPCGAsync::AsyncProcessingRangeEx(&Context->AsyncState, NumIterations, Initialize, ProcessRange, MoveDataRange, Finished, bEnableTimeSlicing)` (`Helpers/PCGAsync.h`), which time-slices and multithreads.
- Blueprint nodes derive from `UPCGBlueprintBaseElement` and override the `Execute(const FPCGDataCollection&, FPCGDataCollection&)` BlueprintNativeEvent; seed helpers are `GetSeedWithContext(GetContextHandle())` and `GetRandomStreamWithContext(GetContextHandle())`.

## ProceduralMeshComponent

Triangle-level control at runtime (plugin and module `ProceduralMeshComponent`). No Nanite support, no automatic LODs.

```csharp
PublicDependencyModuleNames.Add("ProceduralMeshComponent");
```

```cpp
// UV0-only overload; a second overload adds UV1, UV2 and UV3 between UV0 and VertexColors
void CreateMeshSection_LinearColor(int32 SectionIndex, const TArray<FVector>& Vertices, const TArray<int32>& Triangles,
    const TArray<FVector>& Normals, const TArray<FVector2D>& UV0, const TArray<FLinearColor>& VertexColors,
    const TArray<FProcMeshTangent>& Tangents, bool bCreateCollision, bool bSRGBConversion = false);

void UpdateMeshSection_LinearColor(int32 SectionIndex, const TArray<FVector>& Vertices, const TArray<FVector>& Normals,
    const TArray<FVector2D>& UV0, const TArray<FLinearColor>& VertexColors,
    const TArray<FProcMeshTangent>& Tangents, bool bSRGBConversion = true);   // true here, false on Create (ProceduralMeshComponent.h)

void ClearMeshSection(int32 SectionIndex);
void ClearAllMeshSections();
void SetMeshSectionVisible(int32 SectionIndex, bool bNewVisibility);
int32 GetNumSections() const;
void AddCollisionConvexMesh(TArray<FVector> ConvexVerts);
void ClearCollisionConvexMeshes();
```

Both the `FColor` `CreateMeshSection` and the `_LinearColor` form are valid in C++; the patterns file uses the `FColor` form. Use whichever matches the colour data you have.

Materials come from `UMeshComponent::SetMaterial(int32 ElementIndex, UMaterialInterface* Material)` - one material slot per section index.

Collision:

- `bUseComplexAsSimpleCollision` (default true) uses the rendered triangles for collision. Accurate, expensive, and cannot be simulated - set it to `false` and feed `AddCollisionConvexMesh` when the mesh must be dynamic.
- `bUseAsyncCooking` moves physics cooking off the game thread. Collision lags a frame or more behind the visual mesh; use it for far-away streamed geometry.

`UpdateMeshSection_LinearColor` moves existing vertices and refreshes collision; a topology change needs `CreateMeshSection_LinearColor`. Build the arrays on a worker thread, then call the component on the game thread; see [async mesh generation](references/procedural-mesh-patterns.md#async-mesh-generation-pattern).

## Dynamic Mesh and Geometry Script

`UDynamicMeshComponent` (`GeometryFramework`, header `Components/DynamicMeshComponent.h`) plus the Geometry Script libraries (`GeometryScriptingCore`) are the modern path: boolean operations, remeshing, normals recomputation, and baking to a `UStaticMesh` asset (editor only - `CopyMeshToStaticMesh` errors "Not currently supported at Runtime" outside `WITH_EDITOR`, `MeshAssetFunctions.cpp`).

```csharp
PublicDependencyModuleNames.AddRange(new string[] { "GeometryFramework", "GeometryScriptingCore" });
```

| Library | Representative functions |
|---|---|
| `UGeometryScriptLibrary_MeshPrimitiveFunctions` | `AppendBox`, `AppendSphereLatLong`, `AppendSphereBox`, `AppendCapsule`, `AppendBoxWithCollision` |
| `UGeometryScriptLibrary_MeshBooleanFunctions` | `ApplyMeshBoolean(TargetMesh, TargetTransform, ToolMesh, ToolTransform, Operation, Options, Debug)` |
| `UGeometryScriptLibrary_MeshDeformFunctions` | `ApplyPerlinNoiseToMesh2(TargetMesh, Selection, Options, Debug)` |
| `UGeometryScriptLibrary_MeshNormalsFunctions` | `RecomputeNormals(TargetMesh, CalculateOptions, bDeferChangeNotifications, Debug)`, `SetPerFaceNormals` |
| `UGeometryScriptLibrary_StaticMeshFunctions` | `CopyMeshToStaticMesh`, `CopyMeshFromStaticMeshV2` |

A worked example is in [dynamic mesh with Geometry Script](references/procedural-mesh-patterns.md#dynamic-mesh-with-geometry-script).

Collision on `UDynamicMeshComponent`: `EnableComplexAsSimpleCollision()`, `SetComplexAsSimpleCollisionEnabled(bool bEnabled, bool bImmediateUpdate)`, `SetSimpleCollisionShapes(const FKAggregateGeom&, bool bUpdateCollision)`, `bDeferCollisionUpdates` + `UpdateCollision(bool bOnlyIfPending)`. `ADynamicMeshActor` ships a component at the root via `GetDynamicMeshComponent()`.

## Instanced static meshes

| | `UInstancedStaticMeshComponent` | `UHierarchicalInstancedStaticMeshComponent` |
|---|---|---|
| Header | `Components/InstancedStaticMeshComponent.h` | `Components/HierarchicalInstancedStaticMeshComponent.h` |
| Best for | Small, frequently mutated sets | Large, mostly static sets |
| Culling | Start/end cull distance | Hierarchical tree plus cull distance |
| Removal | Cheap | Triggers a tree rebuild (`bAutoRebuildTreeOnInstanceChanges`, `BuildTreeIfOutdated`) |

```cpp
virtual int32 AddInstance(const FTransform& InstanceTransform, bool bWorldSpace = false);
virtual TArray<int32> AddInstances(const TArray<FTransform>& InstanceTransforms, bool bShouldReturnIndices,
    bool bWorldSpace = false, bool bUpdateNavigation = true);
virtual bool UpdateInstanceTransform(int32 InstanceIndex, const FTransform& NewInstanceTransform,
    bool bWorldSpace = false, bool bMarkRenderStateDirty = false, bool bTeleport = false);
virtual bool BatchUpdateInstancesTransforms(int32 StartInstanceIndex, const TArray<FTransform>& NewInstancesTransforms,
    bool bWorldSpace = false, bool bMarkRenderStateDirty = false, bool bTeleport = false);
bool GetInstanceTransform(int32 InstanceIndex, FTransform& OutInstanceTransform, bool bWorldSpace = false) const;
virtual bool RemoveInstance(int32 InstanceIndex);
virtual bool RemoveInstances(const TArray<int32>& InstancesToRemove);
virtual void PreAllocateInstancesMemory(int32 AddedInstanceCount);
int32 GetNumInstances() const;
virtual void SetNumCustomDataFloats(int32 InNumCustomDataFloats);
virtual bool SetCustomDataValue(int32 InstanceIndex, int32 CustomDataIndex, float CustomDataValue,
    bool bMarkRenderStateDirty = false);
void SetCullDistances(int32 StartCullDistance, int32 EndCullDistance);
const TArray<FBodyInstance*>& GetInstanceBodies() const;
```

Per-instance floats set with `SetNumCustomDataFloats` / `SetCustomDataValue` are read in materials through the PerInstanceCustomData node. Cull properties: `InstanceStartCullDistance`, `InstanceEndCullDistance`, `InstanceLODDistanceScale`, `bUseGpuLodSelection`.

Batch large populations: `PreAllocateInstancesMemory` first, build the whole `TArray<FTransform>`, then one `AddInstances` call. A full seeded scatter that traces onto terrain and fills per-instance custom data is in [vegetation scatter](references/procedural-mesh-patterns.md#vegetation-scatter-hism).

Foliage (module `Foliage`): painted foliage lives on `AInstancedFoliageActor` backed by `UFoliageInstancedStaticMeshComponent`; simulation-driven placement uses `UProceduralFoliageComponent` with a `UProceduralFoliageSpawner`. PCG's Static Mesh Spawner node is usually the better fit for graph-driven scatter.

## Splines

```cpp
// USplineComponent - Components/SplineComponent.h
void AddSplinePoint(const FVector& Position, ESplineCoordinateSpace::Type CoordinateSpace, bool bUpdateSpline = true);
void SetSplinePoints(const TArray<FVector>& Points, ESplineCoordinateSpace::Type CoordinateSpace, bool bUpdateSpline = true);
void SetSplinePointType(int32 PointIndex, ESplinePointType::Type Type, bool bUpdateSpline = true);
void SetTangentsAtSplinePoint(int32 PointIndex, const FVector& InArriveTangent, const FVector& InLeaveTangent,
    ESplineCoordinateSpace::Type CoordinateSpace, bool bUpdateSpline = true);
void SetClosedLoop(bool bInClosedLoop, bool bUpdateSpline = true);
virtual void UpdateSpline();
float GetSplineLength() const;
FVector GetLocationAtDistanceAlongSpline(float Distance, ESplineCoordinateSpace::Type CoordinateSpace) const;
FTransform GetTransformAtDistanceAlongSpline(float Distance, ESplineCoordinateSpace::Type CoordinateSpace,
    bool bUseScale = false) const;
void GetLocationAndTangentAtSplinePoint(int32 PointIndex, FVector& Location, FVector& Tangent,
    ESplineCoordinateSpace::Type CoordinateSpace) const;
float FindInputKeyClosestToWorldLocation(const FVector& WorldLocation) const;
```

`ESplinePointType::Type`: `Linear`, `Curve`, `Constant`, `CurveClamped`, `CurveCustomTangent`. `ESplineCoordinateSpace::Type`: `Local`, `World`.

Pass `bUpdateSpline = false` while batching edits and call `UpdateSpline()` once; space instances by distance, not input key. Reasons: [Common Mistakes](#common-mistakes).

```cpp
// USplineMeshComponent - one deformed mesh per spline segment
void AMyRoadActor::BuildSegment(USplineComponent* Spline, UStaticMesh* RoadMesh, int32 SegmentIndex)
{
    USplineMeshComponent* SegmentMesh = NewObject<USplineMeshComponent>(this);
    SegmentMesh->SetMobility(EComponentMobility::Movable);
    SegmentMesh->SetupAttachment(Spline);
    SegmentMesh->SetStaticMesh(RoadMesh);
    SegmentMesh->SetForwardAxis(ESplineMeshAxis::X, /*bUpdateMesh=*/false);
    SegmentMesh->RegisterComponent();

    FVector StartPos, StartTangent, EndPos, EndTangent;
    Spline->GetLocationAndTangentAtSplinePoint(SegmentIndex, StartPos, StartTangent, ESplineCoordinateSpace::Local);
    Spline->GetLocationAndTangentAtSplinePoint(SegmentIndex + 1, EndPos, EndTangent, ESplineCoordinateSpace::Local);
    SegmentMesh->SetStartAndEnd(StartPos, StartTangent, EndPos, EndTangent, /*bUpdateMesh=*/true);
}
```

## Noise and deterministic random

```cpp
#include "Math/RandomStream.h"
#include "Math/UnrealMathUtility.h"

// All three return a continuous value in [-1, 1]
float SampleNoise(const FVector& Position, float Frequency)
{
    const float N1 = FMath::PerlinNoise1D(Position.X * Frequency);
    const float N2 = FMath::PerlinNoise2D(FVector2D(Position.X, Position.Y) * Frequency);
    const float N3 = FMath::PerlinNoise3D(Position * Frequency);
    return (N1 + N2 + N3) / 3.f;
}

FTransform MakeSeededTransform(int32 Seed, const FVector& Origin)
{
    FRandomStream Stream(Seed);
    const float Unit = Stream.GetFraction();              // [0, 1), same as FRand()
    const double Offset = Stream.FRandRange(-50.0, 50.0);
    const int32 Variant = Stream.RandRange(0, 3);         // inclusive on both ends
    const FVector Direction = Stream.VRand();             // uniform unit vector

    return FTransform(FRotator(0.0, Unit * 360.0, 0.0),
                      Origin + Direction * Offset,
                      FVector(1.0 + Variant * 0.1));
}
```

Determinism rules:

- Derive every stream from one project seed. `FRandomStream::Initialize(int32)` resets a stream; `GetCurrentSeed()` / `GetInitialSeed()` let you checkpoint one.
- Inside PCG and for networked generation, follow the [determinism checklist](references/pcg-node-reference.md#determinism-checklist).

## Deprecated — do not use

| Do not emit | Use in 5.8 | Marked by |
|---|---|---|
| `FSimplePCGElement` | `IPCGElement` | `UE_DEPRECATED(5.4)` in `PCGElement.h` |
| `IPCGElement::Initialize(const FPCGDataCollection&, TWeakObjectPtr<UPCGComponent>, const UPCGNode*)` | `Initialize(const FPCGInitializeElementParams&)` | `UE_DEPRECATED(5.6)` in `PCGElement.h` |
| `FPCGContext::SourceComponent` | `FPCGContext::ExecutionSource` | `UE_DEPRECATED(5.6)` in `PCGContext.h` |
| `FPCGContext::GetComponentName()` | `GetExecutionSourceName()` | `UE_DEPRECATED(5.6)` in `PCGContext.h` |
| `FPCGContext::Stack` | `GetStack()` | `UE_DEPRECATED(5.6)` in `PCGContext.h` |
| `UPCGSpatialData::IntersectWith/ProjectOn/UnionWith/Subtract/CopyInternal` without a context | overloads taking `FPCGContext*` | `UE_DEPRECATED(5.5)` in `Data/PCGSpatialData.h` |
| `ToPointData()` (no context) | `ToBasePointData(FPCGContext*)` / `ToBasePointDataWithContext` | `DeprecatedFunction` in `Data/PCGSpatialData.h` |
| `UPCGPointData::GetOctree()` / `IsOctreeDirty()` | `GetPointOctree()` / `IsPointOctreeDirty()` | `UE_DEPRECATED(5.6)` in `Data/PCGPointData.h` |
| `UPCGComponent::CleanupLocal(bRemoveComponents, bSave)` | `CleanupLocal(bRemoveComponents)` | `UE_DEPRECATED(5.6)` in `PCGComponent.h` |
| `UPCGComponent::GenerateLocal(..., EPCGHiGenGrid Grid, ...)` | overload taking a `uint32` grid size | `UE_DEPRECATED(5.8)` in `PCGComponent.h` |
| `UPCGGraph::HiGenExponential` / `GetGridExponential()` | `HiGenGridSizeMultiplier` / `GetGridSizeMultiplier()` | `UE_DEPRECATED(5.8)` in `PCGGraph.h` |
| `UPCGGraph::bIsEditorOnly` | `ShouldCook` (`FPerPlatformBool`) | `UE_DEPRECATED(5.8)` in `PCGGraph.h` |
| `UPCGSettings::BP_GetTypeUnionOfIncidentEdges` | `GetTypeUnionIDOfIncidentEdges` | `UE_DEPRECATED(5.7)` in `PCGSettings.h` |
| `UInstancedStaticMeshComponent::InstanceBodies` | `GetInstanceBodies()` | `UE_DEPRECATED(5.8)` in `Components/InstancedStaticMeshComponent.h` |
| `UInstancedStaticMeshComponent::InitInstanceBody` | `InstancePhysicsBodies` | `UE_DEPRECATED(5.8)` in `Components/InstancedStaticMeshComponent.h` |
| `ApplyPerlinNoiseToMesh` | `ApplyPerlinNoiseToMesh2` | `UE_DEPRECATED(5.7)` in `GeometryScript/MeshDeformFunctions.h` |
| `CopyMeshToStaticMesh` without `bUseSectionMaterials` | overload taking `bUseSectionMaterials` | `UE_DEPRECATED(5.5)` in `GeometryScript/MeshAssetFunctions.h` |

## Common Mistakes

**Iterating `FPCGPoint` arrays in a custom element:** `GetPoints()` only exists on `UPCGPointData`, so PCG silently converts every input and you pay a full copy. Override `SupportsBasePointDataInputs` to return `true` and read `FConstPCGPointValueRanges`.

**Forgetting `AllocateProperties` before writing:** `FPCGPointValueRanges` built with `bAllocate = false` leaves unallocated ranges empty, so indexing them fails the `checkf` range check (`Utils/PCGValueRange.h`). Call `SetNumPoints` then `AllocateProperties` for every property you intend to write.

**`GenerateLocal` in multiplayer:** it is not a network function, so clients never generate. Use `Generate(bool bForce)` (`NetMulticast, Reliable`) and replicate the seed.

**Generating from `Tick`:** PCG generation schedules graph tasks. Use `GenerateOnDemand` and call `Generate` only when inputs change, or `GenerateAtRuntime` and let the scheduler budget it.

**Caching a node that spawns actors:** leaving `IsCacheable` at `true` for a node that creates actors or components produces duplicated or missing artifacts on regeneration. Return `false`.

**Expecting `UpdateMeshSection_LinearColor` to change topology:** it only rewrites existing vertices. Adding or removing triangles requires `CreateMeshSection_LinearColor`.

**Clockwise triangle winding:** front faces are counter-clockwise, so clockwise triangles vanish under back-face culling.

**Calling `AddSplinePoint` with `bUpdateSpline = true` in a loop:** each call rebuilds the whole reparameterization table. Pass `false` and call `UpdateSpline()` once.

**Spacing instances by spline input key:** the key is not proportional to arc length. Step by distance and use `GetTransformAtDistanceAlongSpline`.

**`bMarkRenderStateDirty = true` on every instance update:** each call re-uploads the instance buffer. Leave it `false` in the loop and call `MarkRenderStateDirty()` once.

**Expecting Nanite from `UProceduralMeshComponent`:** it has no Nanite path. Bake to a `UStaticMesh` in the editor with `CopyMeshToStaticMesh` (editor-only) or scatter Nanite static meshes with PCG and instanced components.

## Related Skills

- `ue-actor-component-architecture` - component construction, registration, attachment and lifecycle for the components created here
- `ue-physics-collision` - collision profiles, body setup, complex vs simple collision, traces used to project scatter onto terrain
- `ue-materials-rendering` - material instances, PerInstanceCustomData, Nanite and virtual texturing for generated geometry
- `ue-world-level-streaming` - World Partition, data layers and HLODs that PCG partitioning and runtime generation build on
- `ue-async-threading` - `ParallelFor`, `Async`, task graph and thread-safety rules for background mesh and point computation
- `ue-mass-entity` - large agent populations, an alternative to instanced components for crowds
- `ue-data-assets-tables` - data assets and data tables that drive generation parameters and mesh/prop tables
- `ue-niagara-effects` - use it instead of this skill when the generated elements are short-lived particles with no collision and no saved placement, such as sparks or falling leaves
