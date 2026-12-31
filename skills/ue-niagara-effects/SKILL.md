---
name: ue-niagara-effects
description: "Use when driving Niagara VFX from C++: spawning a system, overriding User parameters, binding data interfaces, sending gameplay data through Niagara Data Channels, pooling components or handling OnSystemFinished. Also use when the user mentions 'Niagara', 'particle system', 'VFX', 'UNiagaraComponent', 'UNiagaraFunctionLibrary', 'SpawnSystemAtLocation', 'SpawnSystemAttached', 'SetVariableFloat', 'User. parameter', 'data interface', 'ENCPoolMethod', 'sim cache', 'lightweight emitter', 'muzzle flash' or 'impact effect'. For particle materials and dynamic material instances, see ue-materials-rendering; for audio-reactive effects, see ue-audio-system."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Niagara Effects

Goal: C++ game code that spawns, parameterizes, feeds and releases Niagara effects with calls that exist in the project's engine, and with no silent failure left unchecked. Assumes Unreal C++ basics (`UCLASS`, `UPROPERTY`, modules).

Niagara ships as the `Niagara` plugin (`Engine/Plugins/FX/Niagara`, enabled by default).

## Principles

These hold on every engine version; the sections below are the UE 5.8 way to meet them.

- Only what the effect author exposed is a contract between the effect and the code.
- Failures are silent (wrong name, wrong type, rejected spawn): confirm against the asset and check every result.
- Effects are cosmetic: none on a dedicated server.
- Reuse components; never spawn per tick.
- Whoever takes a manual handle or a subscription releases it.
- Events go through Data Channels, lasting state through parameters.

## Done when

- The module builds against the project's engine. If you cannot build, report "not built".
- Every `User.` name and type in the code is confirmed against the asset (`GetAllUserParameters`) or listed as an asset-side requirement.
- Every spawn result is null-checked.
- Every `ManualRelease` component and every Data Channel subscription is released, also in `EndPlay`.
- The code was read against Common Mistakes and Deprecated.
- The report says whether the effect was seen running. If not, report "untested".

Blocked: after 2 failed build fixes made against the headers, stop and report the error, the header signature and what you tried to whoever gave you the task.

## Context

**Engine version.** Verified against the UE 5.8 headers. Check the project's version first (`EngineAssociation` in the `.uproject`). If it is not 5.8, or a call here does not compile, the installed engine headers win: open the header this skill names and use its signature.

**Project.** Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, Gameplay Ability System (GAS) and networking setup). If it is missing, read module names from the `.uproject` and `Build.cs` and continue; do not create it unless asked.

**Asset side.** This skill covers C++ only; the effect author edits the asset in the Niagara editor. When the code needs something on the asset (a `User.` parameter, `PoolPrimeSize`, fixed tick, `bUseLUT` off), or the asset does not exist yet, do not guess a name: code against a named requirement, list each one in your report for the effect author, and say that the code is a silent no-op until it is met.

**Questions.** Find the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

| Request is about… | Go to |
|---|---|
| Asset, emitter and component relationships | [System and Component Model](#system-and-component-model) |
| Firing an effect, attaching a trail | [Spawning Systems](#spawning-systems) |
| Activate, reset, pause, seek | [Lifecycle Control](#lifecycle-control) |
| Pushing floats, colors, vectors into an effect | [Setting User Parameters](#setting-user-parameters) |
| Skeletal/static mesh, curve, array, texture data interfaces (DIs) | [Data Interfaces](#data-interfaces) |
| Exposing game-specific data to Niagara scripts | [Custom Data Interfaces](#custom-data-interfaces) |
| Gameplay events into Niagara, VFX-to-VFX messaging | [Niagara Data Channels](#niagara-data-channels) |
| Knowing when an effect is done | [Completion Callbacks](#completion-callbacks) |
| Recording and replaying a simulation | [Simulation Caches](#simulation-caches) |
| Cheap high-count emitters | [Lightweight Emitters](#lightweight-emitters) |
| Spawn cost, reuse, priming | [Component Pooling](#component-pooling) |
| Culling, tick order, determinism | [Scalability and Tick Behavior](#scalability-and-tick-behavior) |
| Build.cs and includes | [Build Setup](#build-setup) |
| A call that no longer compiles or is marked deprecated | [Deprecated - do not use](#deprecated---do-not-use) |
| Reviewing finished Niagara code for known pitfalls | [Common Mistakes](#common-mistakes) |

## System and Component Model

```
UNiagaraSystem                    asset; holds TArray<FNiagaraEmitterHandle>
  └── FNiagaraEmitterHandle       GetEmitterBase() -> UNiagaraEmitterBase
        ├── UNiagaraEmitter       ENiagaraEmitterMode::Standard (stateful, scripted)
        └── UNiagaraStatelessEmitter  ENiagaraEmitterMode::Stateless (lightweight)
UNiagaraComponent                 runtime instance; GetSystemInstanceController()
```

Authors expose parameters to C++ by placing them in the `User.` namespace in the Niagara editor. Only `User.*` parameters can be overridden at runtime; `System.*`, `Emitter.*`, `Particle.*` and `Module.*` are simulation-internal.

Discover what an asset exposes without opening the editor:

```cpp
#include "NiagaraFunctionLibrary.h"

// FNiagaraUserParameterInfo: ParameterName, ParameterType, TypeName.
const TArray<FNiagaraUserParameterInfo> Params = UNiagaraFunctionLibrary::GetAllUserParameters(ImpactSystem);
// FNiagaraMinimalEmitterInfo: EmitterName, bIsEnabled, bIsLightweight, UsedRendererMaterials, UsedRendererMeshes.
const TArray<FNiagaraMinimalEmitterInfo> Emitters = UNiagaraFunctionLibrary::GetAllEmitters(ImpactSystem);
```

## Spawning Systems

```cpp
#include "NiagaraComponent.h"
#include "NiagaraFunctionLibrary.h"

// One-shot at a world location. Returns nullptr on dedicated servers and when the
// pre-cull check rejects the spawn, so always null-check.
UNiagaraComponent* ImpactVFX = UNiagaraFunctionLibrary::SpawnSystemAtLocation(
    this,                                            // const UObject* WorldContextObject
    ImpactSystem,                                    // UNiagaraSystem*
    HitLocation,                                     // FVector Location
    FRotator::ZeroRotator,                           // FRotator Rotation
    FVector(1.0f),                                   // FVector Scale
    /*bAutoDestroy=*/ true,
    /*bAutoActivate=*/ true,
    ENCPoolMethod::AutoRelease,
    /*bPreCullCheck=*/ true);

if (ImpactVFX)
{
    ImpactVFX->SetVariableVec3(FName("User.HitNormal"), HitNormal);
    ImpactVFX->SetVariableLinearColor(FName("User.HitColor"), DamageColor);
}
```

Attached, persistent effect. Note the argument order: `bAutoDestroy` comes before `bAutoActivate` here.

```cpp
UNiagaraComponent* TrailVFX = UNiagaraFunctionLibrary::SpawnSystemAttached(
    TrailSystem,
    WeaponMesh,                                      // USceneComponent* AttachToComponent
    FName("MuzzleSocket"),                           // FName AttachPointName
    FVector::ZeroVector,
    FRotator::ZeroRotator,
    EAttachLocation::SnapToTarget,
    /*bAutoDestroy=*/ false,
    /*bAutoActivate=*/ true,
    ENCPoolMethod::ManualRelease,
    /*bPreCullCheck=*/ true);
```

A second `SpawnSystemAttached` overload inserts `FVector Scale` after `Rotation` and then orders the tail as `LocationType, bAutoDestroy, PoolingMethod, bAutoActivate, bPreCullCheck`. Pick one overload deliberately; the two are easy to confuse.

`SpawnSystemAtLocationWithParams` and `SpawnSystemAttachedWithParams` take a single `FFXSystemSpawnParameters` struct (`Particles/ParticleSystemComponent.h`) when you want named fields instead of a long argument list. That struct carries `EPSCPoolMethod PoolingMethod`, not `ENCPoolMethod`.

For an effect that repeats on one actor, own the component instead of spawning per event:

```cpp
// Header:
UPROPERTY(VisibleAnywhere, Category = "VFX")
TObjectPtr<UNiagaraComponent> EngineTrailVFX;

// Constructor:
EngineTrailVFX = CreateDefaultSubobject<UNiagaraComponent>(TEXT("EngineTrailVFX"));
EngineTrailVFX->SetupAttachment(GetRootComponent());
EngineTrailVFX->SetAutoActivate(false);

// Gameplay. SetAsset resets existing override parameters unless you opt out,
// so re-apply User parameters after a swap or pass false.
EngineTrailVFX->SetAsset(BoostTrailSystem, /*bResetExistingOverrideParameters=*/ true);
EngineTrailVFX->Activate(/*bReset=*/ true);
```

## Lifecycle Control

```cpp
NiagaraComp->Activate(/*bReset=*/ false);   // resume
NiagaraComp->Activate(/*bReset=*/ true);    // restart from scratch
NiagaraComp->Deactivate();                  // stop spawning, let particles drain
NiagaraComp->DeactivateImmediate();         // kill particles now
NiagaraComp->ResetSystem();                 // restart from time 0
NiagaraComp->ReinitializeSystem();          // full re-init; more expensive than ResetSystem
NiagaraComp->SetPaused(true);
NiagaraComp->SetAutoDestroy(true);

// Warm-up: advance age before the effect becomes visible.
NiagaraComp->SetDesiredAge(2.5f);
NiagaraComp->SeekToDesiredAge(2.5f);

// Deterministic stepping for cutscenes and tests.
NiagaraComp->AdvanceSimulation(/*TickCount=*/ 30, /*TickDeltaSeconds=*/ 0.0166f);
```

## Setting User Parameters

Setters take an `FName` including the namespace prefix. They are silent no-ops when the name or the type does not match the asset.

```cpp
NiagaraComp->SetVariableFloat(FName("User.DamageAmount"), 150.0f);
NiagaraComp->SetVariableBool(FName("User.bIsCritical"), bIsCriticalHit);
NiagaraComp->SetVariableVec3(FName("User.TargetDirection"), AimDirection);
NiagaraComp->SetVariableLinearColor(FName("User.TintColor"), FLinearColor::Red);
// Same form: the Int, Vec2, Vec4, Quat and Matrix setters (type table linked below).

// Positions go through the setter that handles large world coordinates (LWC), not SetVariableVec3.
NiagaraComp->SetVariablePosition(FName("User.WorldOrigin"), WorldSpaceOrigin);

// Object-valued parameters. Same form: the Actor, Material, StaticMesh, Texture and
// TextureRenderTarget setters (type table linked below).
NiagaraComp->SetVariableObject(FName("User.TargetMesh"), TargetMeshComponent);

// Getters report success through an out parameter and are [[nodiscard]].
bool bIsValid = false;
const float CurrentRate = NiagaraComp->GetVariableFloat(FName("User.EmitRate"), bIsValid);
```

The full C++-to-Niagara type table and the array function library matrix are in [niagara-parameter-types.md](references/niagara-parameter-types.md).

## Data Interfaces

Data interfaces are `UNiagaraDataInterface` subclasses exposed as `User.*` parameters of DI type. Bind them with the typed helpers in `UNiagaraFunctionLibrary`, which take the parameter name as `const FString&`.

```cpp
UNiagaraFunctionLibrary::OverrideSystemUserVariableSkeletalMeshComponent(
    NiagaraComp, TEXT("User.SourceMesh"), GetMesh());

// Bone, socket and sampling-region filters: "Mesh DIs" in the reference linked below.

UNiagaraFunctionLibrary::OverrideSystemUserVariableStaticMeshComponent(
    NiagaraComp, TEXT("User.ScatterMesh"), ScatterMeshComponent);

UNiagaraFunctionLibrary::SetTextureObject(NiagaraComp, TEXT("User.FlowTexture"), FlowTexture);
```

Array DIs are the workhorse for pushing gameplay data per frame. These helpers take `FName`:

```cpp
#include "NiagaraDataInterfaceArrayFunctionLibrary.h"

TArray<FVector> Waypoints = BuildWaypoints();
UNiagaraDataInterfaceArrayFunctionLibrary::SetNiagaraArrayVector(
    NiagaraComp, FName("User.Waypoints"), Waypoints);
// Single-index setters (SetNiagaraArrayFloatValue): array matrix in niagara-parameter-types.md.
```

Fetch a DI object when you need to mutate it directly:

```cpp
#include "NiagaraDataInterfaceCurve.h"

UNiagaraDataInterfaceCurve* CurveDI =
    UNiagaraFunctionLibrary::GetDataInterface<UNiagaraDataInterfaceCurve>(
        NiagaraComp, FName("User.SpeedCurve"));
// Null-check, then mutate. The curve-key example, with the UpdateLUT() guard and the
// bUseLUT (lookup table, LUT) rule, is under "Curve DIs" in the reference linked below.
```

The non-template overload `GetDataInterface(UClass* DIClass, UNiagaraComponent*, FName)` covers the case where the class is only known at runtime. The built-in DI catalogue with header paths, properties and sim-target support is in [niagara-data-interfaces.md](references/niagara-data-interfaces.md).

## Custom Data Interfaces

Subclass `UNiagaraDataInterface` (`NiagaraDataInterface.h`). The function list is editor-only data: override `GetFunctionsInternal(TArray<FNiagaraFunctionSignature>& OutFunctions) const` inside `#if WITH_EDITORONLY_DATA`. The full class template, with CPU function binding, `Equals` / `CopyToInternal` and GPU support, is in [niagara-data-interfaces.md](references/niagara-data-interfaces.md).

## Niagara Data Channels

Data Channels are the supported bridge between gameplay code and Niagara, and between independent systems. A channel is a `UNiagaraDataChannelAsset` describing a payload; writers publish elements, Niagara emitters and game code read them.

```cpp
#include "NiagaraDataChannelAccessContext.h"
#include "NiagaraDataChannelAccessor.h"
#include "NiagaraDataChannelAsset.h"
#include "NiagaraDataChannelFunctionLibrary.h"

void AMyProjectile::ReportImpact(const FVector& ImpactPoint, const FVector& ImpactNormal)
{
    // Legacy search-parameter form: see the note at the end of this section.
    const FNiagaraDataChannelSearchParameters SearchParams(GetRootComponent());

    UNiagaraDataChannelWriter* Writer = UNiagaraDataChannelLibrary::WriteToNiagaraDataChannel(
        this,
        ImpactChannel,                       // UPROPERTY() TObjectPtr<UNiagaraDataChannelAsset>
        SearchParams,
        /*Count=*/ 1,
        /*bVisibleToGame=*/ false,
        /*bVisibleToCPU=*/ true,
        /*bVisibleToGPU=*/ true,
        TEXT("MyProjectileImpact"));

    if (Writer)
    {
        Writer->WritePosition(FName("Position"), 0, ImpactPoint);
        Writer->WriteVector(FName("Normal"), 0, ImpactNormal);
    }
}
```

Reading back on the game side: `ReadFromNiagaraDataChannel(this, ImpactChannel, SearchParams, /*bReadPreviousFrame=*/ true)` returns a `UNiagaraDataChannelReader*`. Null-check it, loop `Index` up to `Reader->Num()`, and read with `Reader->ReadPosition(FName("Position"), Index, bValid)`, which reports success through the `bool` out parameter `bValid`.

`SubscribeToNiagaraDataChannel(WorldContextObject, Channel, SearchParams, UpdateDelegate, UnsubscribeToken)` pushes an `FOnNewNiagaraDataChannelPublish` callback whenever new elements are published; its `FNiagaraDataChannelUpdateContext` carries `Reader`, `FirstNewDataIndex`, `LastNewDataIndex` and `NewElementCount`. Pair every subscription with `UnsubscribeFromNiagaraDataChannel` using the stored token.

`UNiagaraDataChannelLibrary` also offers `GetDataChannelElementCount`, single-element `ReadFromNiagaraDataChannelSingle` / `WriteToNiagaraDataChannelSingle`, and `_WithContext` variants that take an `FNDCAccessContextInst` instead of `FNiagaraDataChannelSearchParameters`.

The write and the read above use the search-parameter overloads: the legacy path, which does not support newer channel types. For a new channel, use the `_WithContext` variant of the same call. This skill does not hold its signature: read it in `NiagaraDataChannelFunctionLibrary.h` of the project's engine. Keep the search-parameter form only to extend code that already uses it, and say so in your report.

## Completion Callbacks

`OnSystemFinished` is `DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FOnNiagaraSystemFinished, class UNiagaraComponent*, PSystem)`, so the handler must be a `UFUNCTION()` declared in a class body.

```cpp
// MyVFXComponent.h
#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"
#include "MyVFXComponent.generated.h"

class UNiagaraComponent;
class UNiagaraSystem;

UCLASS(ClassGroup = (Custom), meta = (BlueprintSpawnableComponent))
class MYGAME_API UMyVFXComponent : public UActorComponent
{
    GENERATED_BODY()

public:
    void PlayBurst(UNiagaraSystem* System, const FVector& Location);

    virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

protected:
    UFUNCTION()
    void HandleVFXFinished(UNiagaraComponent* FinishedComponent);

    UPROPERTY(Transient)
    TObjectPtr<UNiagaraComponent> ActiveVFX;
};
```

```cpp
// MyVFXComponent.cpp
#include "MyVFXComponent.h"

#include "NiagaraComponent.h"
#include "NiagaraFunctionLibrary.h"

void UMyVFXComponent::PlayBurst(UNiagaraSystem* System, const FVector& Location)
{
    ActiveVFX = UNiagaraFunctionLibrary::SpawnSystemAtLocation(
        this, System, Location, FRotator::ZeroRotator, FVector(1.0f),
        /*bAutoDestroy=*/ false, /*bAutoActivate=*/ true, ENCPoolMethod::ManualRelease);
    if (ActiveVFX)
    {
        ActiveVFX->OnSystemFinished.AddDynamic(this, &UMyVFXComponent::HandleVFXFinished);
    }
}

void UMyVFXComponent::HandleVFXFinished(UNiagaraComponent* FinishedComponent)
{
    FinishedComponent->OnSystemFinished.RemoveDynamic(this, &UMyVFXComponent::HandleVFXFinished);
    FinishedComponent->ReleaseToPool();
    ActiveVFX = nullptr;
}

void UMyVFXComponent::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
    if (ActiveVFX)
    {
        ActiveVFX->OnSystemFinished.RemoveDynamic(this, &UMyVFXComponent::HandleVFXFinished);
        ActiveVFX->ReleaseToPool();   // ManualRelease components leak unless released
        ActiveVFX = nullptr;
    }
    Super::EndPlay(EndPlayReason);
}
```

## Simulation Caches

A `UNiagaraSimCache` records simulation frames and plays them back deterministically - useful for cinematics, network-visible hero effects and regression tests.

```cpp
#include "NiagaraComponent.h"
#include "NiagaraSimCache.h"
#include "NiagaraSimCacheFunctionLibrary.h"

UNiagaraSimCache* Cache = UNiagaraSimCacheFunctionLibrary::CreateNiagaraSimCache(this);

FNiagaraSimCacheCreateParameters CreateParameters;
UNiagaraSimCache* OutCache = nullptr;
UNiagaraSimCacheFunctionLibrary::CaptureNiagaraSimCacheImmediate(
    Cache, CreateParameters, NiagaraComp, OutCache,
    /*bAdvanceSimulation=*/ false, /*AdvanceDeltaTime=*/ 0.01666f);

// Play a cache back on any component running the same system, then hand control
// back to the live simulation.
NiagaraComp->SetSimCache(Cache, /*bResetSystem=*/ true);
NiagaraComp->ClearSimCache(/*bResetSystem=*/ true);
```

`UNiagaraSimCache` exposes `IsCacheValid()`, `CanRead(UNiagaraSystem*)`, `GetNumFrames()`, `GetStartSeconds()` and `GetDurationSeconds()`. Data interfaces that hold their own state participate through `INiagaraSimCacheCustomStorageInterface`.

## Lightweight Emitters

`FNiagaraEmitterHandle::GetEmitterMode()` reports which of the 2 modes of the [model](#system-and-component-model) an emitter has. A `Stateless` emitter is a fixed-cost analytic emitter with no per-particle simulation buffers. Stateless emitters are authored in the Niagara editor and cost far less on CPU and memory; prefer them for ambient, high-instance-count effects.

`UNiagaraStatelessEmitter` lives in the module-internal `Internal/Stateless/NiagaraStatelessEmitter.h`, so game modules cannot include it. Drive stateless emitters the same way as any other system - through `UNiagaraComponent` and `User.` parameters. To detect them from game code, read `bIsLightweight` on `FNiagaraMinimalEmitterInfo` from `UNiagaraFunctionLibrary::GetAllEmitters`.

## Component Pooling

`ENCPoolMethod` on every spawn call selects pool behavior: `None`, `AutoRelease` or `ManualRelease`. What each one does, and the hidden internal values, are in [ENCPoolMethod Values](references/niagara-parameter-types.md#encpoolmethod-values).

```cpp
#include "NiagaraComponentPool.h"
#include "NiagaraWorldManager.h"

// Prime one world before a gameplay-critical moment. Call the pool directly:
// FNiagaraWorldManager::PrimePool / PrimePoolForAllWorlds are not NIAGARA_API
// (see NiagaraWorldManager.h) and fail to link from a game module.
if (FNiagaraWorldManager* WorldMan = FNiagaraWorldManager::Get(GetWorld()))
{
    WorldMan->GetComponentPool()->PrimePool(ExplosionSystem, GetWorld());
}
```

Pool capacity is a per-system property on the asset (`MaxPoolSize`, `PoolPrimeSize` on `UFXSystemAsset`, `Particles/ParticleSystem.h`); priming creates `min(PoolPrimeSize, MaxPoolSize)` components and `PoolPrimeSize` defaults to 0, so priming is a no-op until the asset sets it (`PrimePool` in `NiagaraComponentPool.cpp`). Global console variables (CVars), each prefixed `FX.NiagaraComponentPool.`: `Enable`, `KillUnusedTime`, `CleanTime`, `Validation`.

## Scalability and Tick Behavior

```cpp
NiagaraComp->SetAllowScalability(true);    // let the scalability manager cull this instance
NiagaraComp->SetTickBehavior(ENiagaraTickBehavior::UsePrereqs);
```

`ENiagaraTickBehavior` values:

- `UsePrereqs`: tick after attachment and data-interface prerequisites. Safest, and the default.
- `UseComponentTickGroup`: ignore prerequisites; use the component's own tick group.
- `ForceTickFirst` / `ForceTickLast`: tick in the first or the last tick group.

Scalability lives in the `UNiagaraEffectType` assigned to the system: `SystemScalabilitySettings`, `EmitterScalabilitySettings`, `CullReaction`, `UpdateFrequency` and an instanced `SignificanceHandler`. It is data-driven; no per-platform C++.

**CPU vs GPU sim**: CPU simulations support every data interface and can be read back; GPU simulations scale to far higher counts but support a narrower DI set and cannot be read back without an explicit readback path.

**Determinism**: for effects that must match across clients, enable fixed tick on the `UNiagaraSystem` asset (`bFixedTickDelta` / `FixedTickDeltaTime`, readable through `HasFixedTickDelta()` and `GetFixedTickDeltaTime()`) and use CPU simulation. Cosmetic effects belong on clients only - guard spawns with `IsRunningDedicatedServer()`.

**Occlusion**: `SetOcclusionQueryMode(ENiagaraOcclusionQueryMode)` / `GetOcclusionQueryMode()` control occlusion queries per component (`Default`, `AlwaysEnabled`, `AlwaysDisabled`).

Niagara Fluids (Beta in 5.8) adds GPU fluid and gas solvers at a high per-frame cost; restrict it to hero effects.

## Build Setup

```csharp
PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "Niagara", "NiagaraCore" });
```

`"NiagaraCore"` is only needed when you derive from `UNiagaraDataInterface`. Headers under `Internal/` (for example `Internal/DataInterface/NiagaraDataInterfaceStaticMesh.h`) are not includable from game modules.

## Deprecated - do not use

| Do not emit | Use in 5.8 | Source |
|---|---|---|
| `SetNiagaraVariableFloat(const FString&, float)` and every other `SetNiagaraVariable*` FString setter | `SetVariableFloat(FName, float)` and the matching `SetVariable*` FName setters | `UE_DEPRECATED(5.3)` in `Public/NiagaraComponent.h` |
| `UNiagaraDataInterface::GetFunctions(TArray<FNiagaraFunctionSignature>&)` | `GetFunctionsInternal(TArray<FNiagaraFunctionSignature>&) const` inside `#if WITH_EDITORONLY_DATA` | `UE_DEPRECATED(5.4)` in `Classes/NiagaraDataInterface.h` |
| `UNiagaraDataInterface::RequiresDistanceFieldData()` | `RequiresGlobalDistanceField()` | `UE_DEPRECATED(5.4)` in `Classes/NiagaraDataInterface.h` |
| `UNiagaraDataInterface::ReadsEmitterParticleData(const FString&)` | `GetEmitterReferencesByName()` | `UE_DEPRECATED(5.4)` in `Classes/NiagaraDataInterface.h` |
| `UNiagaraDataInterface::PostCompile()` with no arguments | the `PostCompile` overload taking the owning system | `UE_DEPRECATED(5.7)` in `Classes/NiagaraDataInterface.h` |
| `UNiagaraDataInterface::IsUsedByCPUEmitter()` / `IsUsedByGPUEmitter()` | `IsUsedWithCPUScript()` / `IsUsedWithGPUScript()` | `UE_DEPRECATED(5.3)` in `Classes/NiagaraDataInterface.h` |
| `UNiagaraComponent::GetSystemInstance()` | `GetSystemInstanceController()` | `UE_DEPRECATED(5.0)` in `Public/NiagaraComponent.h` |
| An abstract or submix-named audio data interface base class | `UNiagaraDataInterfaceAudioSpectrum` or `UNiagaraDataInterfaceAudioOscilloscope`, each with a `USoundSubmix* Submix` property | only three concrete audio DIs exist, in `Classes/NiagaraDataInterfaceAudio*.h` |
| Treating `ENCPoolMethod::FreeInPool` as a spawn argument | `None`, `AutoRelease` or `ManualRelease` | `UMETA(Hidden)` in `Public/NiagaraComponentPoolMethodEnum.h` |

## Common Mistakes

**Assuming there is no C++ event path into Niagara:** there is. Use Data Channels (`UNiagaraDataChannelLibrary`) for gameplay-to-Niagara events rather than toggling a `User.` bool and hoping the spawn script samples it on the right tick.

**Spawning a component every tick:** `SpawnSystemAtLocation` inside `Tick` creates and destroys a component per frame. Create the component once, or spawn with `ENCPoolMethod::AutoRelease` on discrete events only.

**Wrong namespace or wrong type:** `SetVariableFloat(FName("Emitter.Speed"), 300.f)` and `SetVariableVec3` on a `Color` parameter both fail silently. The author must expose the value as `User.Speed`, the setter must match the authored type, and world positions go through `SetVariablePosition` so LWC is handled.

**Ignoring the return value of a spawn call:** it can be `nullptr` (see Spawning Systems). Null-check before touching the component.

**`UFUNCTION()` on an out-of-line definition:** the macro only has meaning inside a `UCLASS` body. A `OnSystemFinished` handler marked `UFUNCTION()` above its `.cpp` definition will not bind; declare it in the header as shown above.

**Holding a pointer to an `AutoRelease` component:** the pool reclaims it as soon as the system completes, and later access is unsafe. Use `ManualRelease` plus `ReleaseToPool()` when you need a lasting handle.

**Treating a data interface like a component:** `UpdateLUT()` is `WITH_EDITORONLY_DATA` and must be guarded, and `MarkRenderStateDirty()` does not exist - `UNiagaraDataInterface` derives from `UObject`. Array changes are picked up on the next simulation tick; curve key changes only if the curve DI has `bUseLUT` off.

## Related Skills

Load one only when the task crosses into that area.

- `ue-project-context`: creates `.agents/ue-project-context.md`
- `ue-module-build-system`: Build.cs dependency lists
- `ue-materials-rendering`: particle materials, dynamic material instances, render targets fed to DIs
- `ue-actor-component-architecture`: component creation, attachment, lifecycle
- `ue-animation-system`: sockets, notifies and bone data for mesh-sampling DIs
- `ue-gameplay-abilities`: GameplayCue-driven effects, ability-scoped VFX ownership
- `ue-audio-system`: submixes and spectrum analysis behind the audio DIs
- `ue-async-threading`: render-thread and task-graph rules for feeding DIs
- `ue-procedural-generation`: point and spline data for array and spline DIs
- `ue-sequencer-cinematics`: Level Sequences, cine cameras, Movie Render Graph
