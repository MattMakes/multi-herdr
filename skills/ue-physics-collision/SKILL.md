---
name: ue-physics-collision
description: "Use when setting up collision channels and profiles, running line/sweep/overlap queries, wiring hit and overlap events, or simulating rigid bodies in Unreal Engine C++. Also use when the user mentions 'collision channel', 'collision profile', 'LineTraceSingleByChannel', 'SweepSingleByChannel', 'OverlapMultiByObjectType', 'FHitResult', 'FCollisionQueryParams', 'FCollisionShape', 'OnComponentHit', 'OnComponentBeginOverlap', 'SetCollisionProfileName', 'SetSimulatePhysics', 'AddRadialImpulse', 'ragdoll', 'Chaos solver', 'ECC_GameTraceChannel1', or 'my overlap never fires'. For component attachment, see ue-actor-component-architecture; for capsule floor checks, see ue-character-movement."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Physics & Collision

Goal: write or fix Unreal Engine C++ collision and physics code that compiles in the project's own engine version and is seen to behave as asked.

The principles (channel kinds, profile order, event conditions) hold across engine versions. The signatures, deprecations and file names were checked against the **UE 5.8** headers. Find the project's engine version first (`EngineAssociation` in the `.uproject`). The project's headers are the authority: where a symbol is missing there, marked `UE_DEPRECATED` or has another signature, follow the header and say so in your result. Header paths are include paths or paths under the engine's `Engine/Source/Runtime/`; search the engine source for the file name.

Collision and physics live in the `Engine` and `PhysicsCore` modules; the simulator is Chaos (`Chaos` / `ChaosSolverEngine` modules). What each module holds is in [Module Dependencies](#module-dependencies).

## Context

Read `.agents/ue-project-context.md` in the root of the game project if it exists (module names, conventions, enabled plugins, Gameplay Ability System and networking setup). Do not stop if it is missing.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code. Ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue.

**Done when:**

1. The code compiles in the project (the build loop is in `ue-build-verify`). If you cannot build, the result says "not compiled".
2. The behaviour was seen once: the handler fires, or the trace hits what it should (debug drawing: [trace-patterns.md](references/trace-patterns.md)). If you cannot run the game, the result says "not observed".
3. The code holds no form from the Deprecated table or Common Mistakes.
4. The result names every line added to `Config/DefaultEngine.ini`: it changes the whole project.

**When blocked:** go through the ordered checklist in [collision-channel-setup.md](references/collision-channel-setup.md) once. If the event or query still fails, stop and report the result of each step to whoever gave you the task. Do not guess. Ask first when all 50 game channel slots are in use, or when the setting lives in an editor asset and not in C++ or ini.

| Request is about… | Go to |
|---|---|
| Channels, profiles, `DefaultEngine.ini`, responses | [Collision Channels and Profiles](#collision-channels-and-profiles) |
| Line traces, sweeps, overlap queries, async traces | [Trace Sweep and Overlap Queries](#trace-sweep-and-overlap-queries) |
| Reading what a query hit | [FHitResult](#fhitresult) |
| `OnComponentHit`, `OnComponentBeginOverlap`, wake/sleep | [Collision Events](#collision-events) |
| Rigid bodies, impulses, forces, mass, damping, sleeping | [Physics Bodies and Forces](#physics-bodies-and-forces) |
| Joints, radial force fields, ragdolls | [Constraints Radial Force and Ragdolls](#constraints-radial-force-and-ragdolls) |
| Friction, restitution, surface types | [Physical Materials](#physical-materials) |
| Solver settings, substepping, CVars, physics-thread ticks | [Chaos Solver and Async Physics](#chaos-solver-and-async-physics) |
| Replicated physics, resimulation, predictive interpolation | [Network Physics](#network-physics) |
| `PhysicsCore`, `Chaos` and other Build.cs modules | [Module Dependencies](#module-dependencies) |
| A call that no longer compiles or is marked deprecated | [Deprecated - do not use](#deprecated---do-not-use) |
| A collision, overlap or hit event that does not behave | the ordered checklist in [collision-channel-setup.md](references/collision-channel-setup.md) |
| Reviewing finished collision code for known pitfalls | [Common Mistakes](#common-mistakes) |

## Collision Channels and Profiles

`ECollisionChannel` (`Engine/EngineTypes.h`) has 8 engine channels, 6 hidden engine slots and 50 game slots (64 total):

```cpp
ECC_WorldStatic, ECC_WorldDynamic, ECC_Pawn, ECC_PhysicsBody,
ECC_Vehicle, ECC_Destructible                 // object channels (what a component IS)
ECC_Visibility, ECC_Camera                    // trace channels (what a query LOOKS FOR)
ECC_GameTraceChannel1 ... ECC_GameTraceChannel50  // project slots, either kind
```

- **Object channel** — every component has exactly one, set with `SetCollisionObjectType`. Matched by `*ByObjectType` queries.
- **Trace channel** — never an object type; a query passes it to `*ByChannel` and each component's response to that channel decides block/overlap/ignore.
- `ECollisionResponse` (`Engine/EngineTypes.h`): `ECR_Ignore`, `ECR_Overlap`, `ECR_Block`.
- `ECollisionEnabled::Type` (`Engine/EngineTypes.h`): `NoCollision`, `QueryOnly`, `PhysicsOnly`, `QueryAndPhysics`, `ProbeOnly`, `QueryAndProbe`.

```cpp
#include "Components/PrimitiveComponent.h"

MyMesh->SetCollisionProfileName(TEXT("BlockAllDynamic"));   // preferred: one call sets everything
MyMesh->SetCollisionEnabled(ECollisionEnabled::QueryAndPhysics);
MyMesh->SetCollisionObjectType(ECC_PhysicsBody);
MyMesh->SetCollisionResponseToAllChannels(ECR_Block);
MyMesh->SetCollisionResponseToChannel(ECC_Pawn, ECR_Overlap);
MyMesh->SetCollisionResponseToChannel(ECC_Camera, ECR_Ignore);

FCollisionResponseContainer Responses(ECR_Ignore);
Responses.SetResponse(ECC_Visibility, ECR_Block);
MyMesh->SetCollisionResponseToChannels(Responses);
```

`SetCollisionProfileName` overwrites every manual response, so apply the profile first and the per-channel overrides after.

Engine profiles ship in `Config/BaseEngine.ini` under `[/Script/Engine.CollisionProfile]`, for example `BlockAllDynamic`, `OverlapAllDynamic`, `Pawn`, `PhysicsActor`, `Trigger` and `Ragdoll`; the full table is in the reference.

Custom channels and profiles are config-only: there is no runtime API to create one. They are lines under the same section of the project's `Config/DefaultEngine.ini`; the reference has the ini forms. Before you add one, look there for an existing channel or profile that fits.

In a `+DefaultChannelResponses=` line, `bTraceType=True` declares a trace channel, `False` an object channel. `+Profiles=` adds or replaces a whole profile; `+EditProfiles=` only patches responses on an existing one (`Engine/CollisionProfile.h`). `UCollisionProfile::Get()` reads the table and `UCollisionProfile::LoadProfileConfig(bool bForceInit)` (`Engine/CollisionProfile.h`) re-reads it after a config change.

See [collision-channel-setup.md](references/collision-channel-setup.md) for full profile sets, the ini reference and the ordered debugging checklist.

## Trace Sweep and Overlap Queries

To pick a call from a need, use the "Choosing a query" table in [trace-patterns.md](references/trace-patterns.md).

All world queries are `const` members of `UWorld` (`Engine/World.h`). Three families, each in `Test` / `Single` / `Multi` form:

| Suffix | Selects by | Extra parameter |
|---|---|---|
| `ByChannel` | the querier's trace channel vs each component's response | `ECollisionChannel TraceChannel`, optional `FCollisionResponseParams` |
| `ByObjectType` | the target component's object channel | `const FCollisionObjectQueryParams&` |
| `ByProfile` | the channel and responses stored in a named profile | `FName ProfileName` |

```cpp
#include "Engine/World.h"
#include "Engine/HitResult.h"
#include "CollisionQueryParams.h"
#include "CollisionShape.h"

FCollisionQueryParams Params(TEXT("MyWeaponTrace"), /*bTraceComplex=*/false, GetOwner());
Params.bReturnPhysicalMaterial = true;   // fills Hit.PhysMaterial
Params.bReturnFaceIndex        = false;  // fills Hit.FaceIndex; expensive
Params.bIgnoreTouches          = true;   // discard ECR_Overlap results (bIgnoreBlocks is the inverse)
Params.bFindInitialOverlaps    = true;   // report shapes already overlapping at Start
Params.MobilityType            = EQueryMobilityType::Any;  // Any | Static | Dynamic
Params.AddIgnoredActor(GetOwner());
Params.AddIgnoredComponent(MyMesh.Get());   // .Get(): a TObjectPtr member is ambiguous (CollisionQueryParams.h)

FHitResult Hit;
GetWorld()->LineTraceSingleByChannel(Hit, Start, End, ECC_Visibility, Params);

TArray<FHitResult> Hits;
GetWorld()->LineTraceMultiByChannel(Hits, Start, End, ECC_GameTraceChannel1, Params);

FCollisionObjectQueryParams ObjParams(ECC_Pawn);
ObjParams.AddObjectTypesToQuery(ECC_PhysicsBody);
GetWorld()->LineTraceSingleByObjectType(Hit, Start, End, ObjParams, Params);

GetWorld()->LineTraceSingleByProfile(Hit, Start, End, TEXT("BlockAll"), Params);

const bool bAnythingThere = GetWorld()->LineTraceTestByChannel(Start, End, ECC_Visibility, Params);
```

`TraceTag` is the first constructor argument; it also drives the `TraceTagAll` / named-tag debug drawing in the console.

Sweeps take a rotation and an `FCollisionShape` (`PhysicsCore/Public/CollisionShape.h`):

```cpp
const FCollisionShape Sphere  = FCollisionShape::MakeSphere(30.f);                  // radius
const FCollisionShape Box     = FCollisionShape::MakeBox(FVector(50.f, 30.f, 80.f));// half-extents
const FCollisionShape Capsule = FCollisionShape::MakeCapsule(34.f, 88.f);           // radius, half-height

GetWorld()->SweepSingleByChannel(Hit, Start, End, FQuat::Identity, ECC_Pawn, Capsule, Params);
GetWorld()->SweepMultiByChannel(Hits, Start, End, FQuat::Identity, ECC_Pawn, Sphere, Params);
GetWorld()->SweepSingleByObjectType(Hit, Start, End, FQuat::Identity, ObjParams, Box, Params);
GetWorld()->SweepSingleByProfile(Hit, Start, End, FQuat::Identity, TEXT("Pawn"), Capsule, Params);
```

`GetCapsuleHalfHeight()` includes the end radius; `GetCapsuleAxisHalfLength()` is the shaft only.

Overlaps are stationary shape tests returning `FOverlapResult` (`Engine/OverlapResult.h`):

```cpp
#include "Engine/OverlapResult.h"

TArray<FOverlapResult> Overlaps;
GetWorld()->OverlapMultiByObjectType(Overlaps, Center, FQuat::Identity,
    FCollisionObjectQueryParams(ECC_Pawn), FCollisionShape::MakeSphere(500.f), Params);
GetWorld()->OverlapMultiByChannel(Overlaps, Center, FQuat::Identity, ECC_Pawn,
    FCollisionShape::MakeSphere(500.f), Params);

const bool bBlocked = GetWorld()->OverlapAnyTestByChannel(Center, FQuat::Identity,
    ECC_WorldStatic, FCollisionShape::MakeBox(FVector(40.f)), Params);

for (const FOverlapResult& Result : Overlaps)
{
    AActor* Actor = Result.GetActor();
    UPrimitiveComponent* Comp = Result.GetComponent();
}
```

`OverlapAnyTestByChannel` stops at the first block **or** touch; `OverlapBlockingTestByChannel` ignores touches. When the query is "what is my own component already touching", use `UPrimitiveComponent::GetOverlappingActors` or `ComponentOverlapComponent` instead of a world query.

Async traces queue this frame and are readable next frame (`Engine/World.h`, `WorldCollision.h`):

```cpp
#include "WorldCollision.h"

// EAsyncTraceType: Test | Single | Multi
FTraceHandle Handle = GetWorld()->AsyncLineTraceByChannel(
    EAsyncTraceType::Single, Start, End, ECC_Visibility, Params);

FTraceDatum Datum;
if (GetWorld()->QueryTraceData(Handle, Datum) && Datum.OutHits.Num() > 0)
{
    const FHitResult& First = Datum.OutHits[0];
}
```

Passing a `FTraceDelegate*` (`DECLARE_DELEGATE_TwoParams(FTraceDelegate, const FTraceHandle&, FTraceDatum&)`) instead calls you back when the batch completes.

See [trace-patterns.md](references/trace-patterns.md) for hitscan, melee sweep, interaction, ground check, AoE, line-of-sight and async sensor patterns, plus the Blueprint-layer `UKismetSystemLibrary` wrappers and performance guidance.

## FHitResult

`Engine/HitResult.h`. `Actor` is no longer a member: the actor is reached through an accessor.

```cpp
Hit.bBlockingHit;        // false for a touch-only result
Hit.bStartPenetrating;   // query began already overlapping; see PenetrationDepth
Hit.Time;                // 0..1 along Start->End; Distance is in cm
Hit.Location;            // where the swept shape's origin ended up
Hit.ImpactPoint;         // surface contact point
Hit.Normal;              // normal opposing movement at Location
Hit.ImpactNormal;        // geometric surface normal at ImpactPoint
Hit.TraceStart;          // and TraceEnd
Hit.Item;                // instance index (instanced static meshes); ElementIndex is the shape index
Hit.FaceIndex;           // needs Params.bReturnFaceIndex
Hit.BoneName;            // bone hit; MyBoneName is our own bone
Hit.PhysMaterial;        // TWeakObjectPtr, needs bReturnPhysicalMaterial

AActor* HitActor = Hit.GetActor();
UPrimitiveComponent* HitComp = Hit.GetComponent();
FActorInstanceHandle Handle = Hit.GetHitObjectHandle(); // lightweight instances
```

For a `Multi` query only the last element can be a blocking hit; every earlier element is a touch.

## Collision Events

Delegates are sparse dynamic multicast, so handlers must be `UFUNCTION()`-declared **in the header** with exactly the delegate's parameter list, or `AddDynamic` fails to bind at runtime. Signatures from `Components/PrimitiveComponent.h` and `GameFramework/Actor.h`:

| Delegate | Parameters |
|---|---|
| `FComponentHitSignature` | `UPrimitiveComponent* HitComponent, AActor* OtherActor, UPrimitiveComponent* OtherComp, FVector NormalImpulse, const FHitResult& Hit` |
| `FComponentBeginOverlapSignature` | `UPrimitiveComponent* OverlappedComponent, AActor* OtherActor, UPrimitiveComponent* OtherComp, int32 OtherBodyIndex, bool bFromSweep, const FHitResult& SweepResult` |
| `FComponentEndOverlapSignature` | `UPrimitiveComponent* OverlappedComponent, AActor* OtherActor, UPrimitiveComponent* OtherComp, int32 OtherBodyIndex` |
| `FComponentWakeSignature` / `FComponentSleepSignature` | `UPrimitiveComponent* WakingComponent` (`SleepingComponent`), `FName BoneName` |
| `FActorBeginOverlapSignature` / `FActorEndOverlapSignature` | `AActor* OverlappedActor, AActor* OtherActor` |
| `FActorHitSignature` | `AActor* SelfActor, AActor* OtherActor, FVector NormalImpulse, const FHitResult& Hit` |

```cpp
// MyPickup.h
#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Engine/HitResult.h"
#include "MyPickup.generated.h"

UCLASS()
class MYGAME_API AMyPickup : public AActor
{
	GENERATED_BODY()

public:
	AMyPickup();

protected:
	virtual void BeginPlay() override;

	UPROPERTY(VisibleAnywhere, Category = "Collision")
	TObjectPtr<class USphereComponent> Trigger;

	UPROPERTY(VisibleAnywhere, Category = "Collision")
	TObjectPtr<class UStaticMeshComponent> Mesh;

	UFUNCTION()
	void OnBeginOverlap(UPrimitiveComponent* OverlappedComponent, AActor* OtherActor,
		UPrimitiveComponent* OtherComp, int32 OtherBodyIndex, bool bFromSweep, const FHitResult& SweepResult);

	UFUNCTION()
	void OnEndOverlap(UPrimitiveComponent* OverlappedComponent, AActor* OtherActor,
		UPrimitiveComponent* OtherComp, int32 OtherBodyIndex);

	UFUNCTION()
	void OnHit(UPrimitiveComponent* HitComponent, AActor* OtherActor,
		UPrimitiveComponent* OtherComp, FVector NormalImpulse, const FHitResult& Hit);
};
```

```cpp
// MyPickup.cpp
#include "MyPickup.h"
#include "Components/SphereComponent.h"
#include "Components/StaticMeshComponent.h"

AMyPickup::AMyPickup()
{
	Trigger = CreateDefaultSubobject<USphereComponent>(TEXT("Trigger"));
	SetRootComponent(Trigger);
	Trigger->SetSphereRadius(120.f);
	Trigger->SetCollisionProfileName(TEXT("OverlapAllDynamic"));
	Trigger->SetGenerateOverlapEvents(true);

	Mesh = CreateDefaultSubobject<UStaticMeshComponent>(TEXT("Mesh"));
	Mesh->SetupAttachment(Trigger);
	Mesh->SetCollisionProfileName(TEXT("PhysicsActor"));
	Mesh->SetSimulatePhysics(true);
	Mesh->SetNotifyRigidBodyCollision(true);   // "Simulation Generates Hit Events"
}

void AMyPickup::BeginPlay()
{
	Super::BeginPlay();

	Trigger->OnComponentBeginOverlap.AddDynamic(this, &AMyPickup::OnBeginOverlap);
	Trigger->OnComponentEndOverlap.AddDynamic(this, &AMyPickup::OnEndOverlap);
	Mesh->OnComponentHit.AddDynamic(this, &AMyPickup::OnHit);
}

void AMyPickup::OnBeginOverlap(UPrimitiveComponent* OverlappedComponent, AActor* OtherActor,
	UPrimitiveComponent* OtherComp, int32 OtherBodyIndex, bool bFromSweep, const FHitResult& SweepResult)
{
	if (OtherActor && OtherActor != this)
	{
		Destroy();
	}
}

void AMyPickup::OnEndOverlap(UPrimitiveComponent* OverlappedComponent, AActor* OtherActor,
	UPrimitiveComponent* OtherComp, int32 OtherBodyIndex)
{
}

void AMyPickup::OnHit(UPrimitiveComponent* HitComponent, AActor* OtherActor,
	UPrimitiveComponent* OtherComp, FVector NormalImpulse, const FHitResult& Hit)
{
	const float ImpactStrength = NormalImpulse.Size();
}
```

Requirements: overlaps need `ECR_Overlap` on at least one side, a non-`ECR_Ignore` pair, and `SetGenerateOverlapEvents(true)` on **both** components (`bGenerateOverlapEvents` is private - `Components/PrimitiveComponent.h`). Simulation hits need `ECR_Block` on both, `QueryAndPhysics` or `PhysicsOnly`, and `SetNotifyRigidBodyCollision(true)` on the simulating component; a swept move (`SetActorLocation(..., true)`, movement components) fires `OnComponentHit` on any blocking hit without that flag (`PrimitiveComponent.cpp`). `OnComponentWake` / `OnComponentSleep` need `bGenerateWakeEvents` on the body (`PhysicsCore/Public/BodyInstanceCore.h`).

## Physics Bodies and Forces

```cpp
MyMesh->SetSimulatePhysics(true);                          // PrimitiveComponent.h
MyMesh->SetEnableGravity(true);
MyMesh->SetMassOverrideInKg(NAME_None, 50.f, true);        // read back with GetMass()
MyMesh->SetLinearDamping(0.1f);                            // also SetAngularDamping
MyMesh->SetUseCCD(true);                                   // continuous collision detection (CCD) for fast bodies
MyMesh->SetConstraintMode(EDOFMode::XYPlane);              // lock to a plane
const bool bSimulating = MyMesh->IsSimulatingPhysics();

MyMesh->AddImpulse(FVector(0.f, 0.f, 1000.f), NAME_None, /*bVelChange=*/false);
MyMesh->AddImpulseAtLocation(FVector(500.f, 0.f, 0.f), Hit.ImpactPoint);         // adds spin
MyMesh->AddRadialImpulse(Center, 500.f, 2000.f, RIF_Linear, /*bVelChange=*/false);
MyMesh->AddForce(FVector(0.f, 0.f, 9800.f), NAME_None, /*bAccelChange=*/false);  // every tick
MyMesh->AddRadialForce(Center, 500.f, 3000.f, RIF_Constant, false);

MyMesh->SetPhysicsLinearVelocity(FVector(0.f, 0.f, 300.f));  // teleports velocity; use sparingly
const FVector Velocity = MyMesh->GetPhysicsLinearVelocity();
MyMesh->WakeRigidBody();                                     // opposite: PutRigidBodyToSleep()
```

`bVelChange=true` / `bAccelChange=true` ignore mass. `ERadialImpulseFalloff` is `RIF_Constant` or `RIF_Linear` (`PhysicsCore/Public/Chaos/ChaosEngineInterface.h`).

`MyMesh->GetBodyInstance()` reaches the body. `FBodyInstanceCore` flags (`PhysicsCore/Public/BodyInstanceCore.h`): `bSimulatePhysics`, `bOverrideMass`, `bEnableGravity`, `bUpdateKinematicFromSimulation`, `bAutoWeld`, `bStartAwake`, `bGenerateWakeEvents`. `FBodyInstance` adds `bUseCCD`, `bNotifyRigidBodyCollision`, `LinearDamping`, `MassScale`, `InertiaTensorScale`, `SleepFamily` and `CustomSleepThresholdMultiplier`. `ESleepFamily` (`Chaos/ChaosEngineInterface.h`) is `Normal`, `Sensitive` or `Custom`; only `Custom` reads the multiplier.

Collision complexity comes from `ECollisionTraceFlag` (`PhysicsCore/Public/BodySetupEnums.h`): `CTF_UseDefault`, `CTF_UseSimpleAndComplex`, `CTF_UseSimpleAsComplex`, `CTF_UseComplexAsSimple`. Complex-as-simple bodies cannot simulate.

## Constraints Radial Force and Ragdolls

`UPhysicsConstraintComponent` (`PhysicsEngine/PhysicsConstraintComponent.h`) wraps an `FConstraintInstance` - the same struct a Physics Asset stores per joint.

```cpp
#include "PhysicsEngine/PhysicsConstraintComponent.h"

UPhysicsConstraintComponent* Joint = NewObject<UPhysicsConstraintComponent>(this);
Joint->SetupAttachment(RootComponent);
Joint->RegisterComponent();
Joint->SetConstrainedComponents(MeshA, NAME_None, MeshB, NAME_None);
Joint->SetLinearXLimit(ELinearConstraintMotion::LCM_Locked, 0.f);
Joint->SetAngularSwing1Limit(EAngularConstraintMotion::ACM_Limited, 45.f);
Joint->SetAngularTwistLimit(EAngularConstraintMotion::ACM_Free, 0.f);
Joint->SetAngularVelocityDriveTwistAndSwing(true, false);
Joint->SetAngularDriveParams(500.f, 50.f, 0.f);
Joint->SetDisableCollision(true);
Joint->BreakConstraint();
```

Motion enums are `ELinearConstraintMotion` (`LCM_Free`, `LCM_Limited`, `LCM_Locked`) and `EAngularConstraintMotion` (`ACM_Free`, `ACM_Limited`, `ACM_Locked`). Editor presets are only combinations of these: Fixed locks all six, Hinge frees one angular axis, Prismatic frees one linear axis, Ball-and-Socket frees all angular. `URadialForceComponent` (`PhysicsEngine/RadialForceComponent.h`) is the drop-in explosion/vacuum component: `Radius`, `Falloff`, `ImpulseStrength`, `bImpulseVelChange`, `bIgnoreOwningActor`, `ForceStrength`, then `FireImpulse()` for a one-shot and `AddObjectTypeToAffect(EObjectTypeQuery)` to filter targets.

Ragdolls run through the skeletal mesh's Physics Asset (`UPhysicsAsset::SkeletalBodySetups`, `ConstraintSetup` - `PhysicsEngine/PhysicsAsset.h`):

```cpp
GetMesh()->SetCollisionProfileName(TEXT("Ragdoll"));
GetMesh()->SetAllBodiesSimulatePhysics(true);                  // SkeletalMeshComponent.h
GetMesh()->SetAllBodiesBelowSimulatePhysics(TEXT("spine_01"), true); // partial ragdoll
GetMesh()->SetPhysicsBlendWeight(1.f);                         // blend animation <-> sim
```

## Physical Materials

`PhysicsCore/Public/PhysicalMaterials/PhysicalMaterial.h`.

```cpp
float Friction;                 // kinetic; also StaticFriction
float Restitution;              // 0 dead, 1 elastic
float Density;                  // g/cm^3, drives mass from shape volume
float SleepLinearVelocityThreshold;   // also SleepAngularVelocityThreshold
int32 SleepCounterThreshold;          // also RaiseMassToPower
TEnumAsByte<EPhysicalSurface> SurfaceType;
// FrictionCombineMode / RestitutionCombineMode are EFrictionCombineMode::Type and only
// apply when bOverrideFrictionCombineMode / bOverrideRestitutionCombineMode is set.

MyMesh->SetPhysMaterialOverride(MyPhysMaterial);   // PrimitiveComponent.h

if (UPhysicalMaterial* PhysMat = Hit.PhysMaterial.Get())   // needs bReturnPhysicalMaterial
{
	const EPhysicalSurface Surface = UPhysicalMaterial::DetermineSurfaceType(PhysMat);
}
```

`EPhysicalSurface` (`PhysicsCore/Public/Chaos/ChaosEngineInterface.h`) is `SurfaceType_Default` plus `SurfaceType1..SurfaceType62`, named in Project Settings > Physics.

## Chaos Solver and Async Physics

Chaos is the only physics backend in 5.8. `FChaosScene` (`PhysicsCore/Public/Chaos/ChaosScene.h`) owns the solver and is driven by `SetUpForFrame`, `StartFrame`, `EndFrame`; `WaitPhysScenes` blocks for results.

Project settings live under `[/Script/Engine.PhysicsSettings]`. The first 6 rows are on `UPhysicsSettingsCore` (`PhysicsSettingsCore.h`), the last 3 on `UPhysicsSettings` (`PhysicsSettings.h`):

| Setting | Meaning |
|---|---|
| `DefaultGravityZ` | world gravity, `-980` default |
| `BounceThresholdVelocity` | below this, restitution is skipped |
| `MaxDepenetrationVelocity` | caps push-out speed; 0 = unlimited |
| `bSimulateSkeletalMeshOnDedicatedServer` | off saves ragdoll cost on servers |
| `DefaultShapeComplexity` | project-wide `ECollisionTraceFlag` |
| `SolverOptions` | `FChaosSolverConfiguration` |
| `bSubstepping` / `MaxSubstepDeltaTime` / `MaxSubsteps` | fixes tunnelling and jitter for small fast bodies |
| `bTickPhysicsAsync` / `AsyncFixedTimeStepSize` | fixed-rate physics thread |
| `PhysicsPrediction` | `FPhysicsPredictionSettings`, gates resimulation |

`FChaosSolverConfiguration` (`Chaos/Public/ChaosSolverConfiguration.h`) exposes `PositionIterations`, `VelocityIterations`, `ProjectionIterations`, `CollisionMarginFraction`, `CollisionCullDistance`, `CollisionMaxPushOutVelocity`.

Diagnostic console variables (CVars) as of 5.8; to confirm one in the project's engine, search the named source file for it:

```
p.Chaos.DebugDraw.Enabled 1                              ChaosDebugDrawComponent.cpp
p.Chaos.DebugDraw.Radius 3000 / p.Chaos.DebugDraw.MaxLines 20000   capture limits
p.Chaos.Solver.Iterations.Position|Velocity|Projection   PBDRigidsSolver.cpp
p.Chaos.Solver.Deterministic / p.Chaos.Solver.UseCCD (global CCD switch)   PBDRigidsSolver.cpp
p.Chaos.DedicatedThreadEnabled                           ChaosSolversModule.cpp
```

With `bTickPhysicsAsync` on, gameplay code that must run in lockstep with the solver uses the async tick instead of `Tick`: set `bAsyncPhysicsTickEnabled` in an actor constructor (protected) or call `SetAsyncPhysicsTickEnabled(true)` on a component (the component field is private) and override `AsyncPhysicsTickActor(float DeltaTime, float SimTime)` (`GameFramework/Actor.h`) or `AsyncPhysicsTickComponent(float DeltaTime, float SimTime)` (`Components/ActorComponent.h`). Feed inputs across the boundary with `UAsyncPhysicsInputComponent` (`Engine/Public/Physics/AsyncPhysicsInputComponent.h`).

Below `FBodyInstance`, bodies are addressed as `Chaos::FPhysicsObject`. `UPrimitiveComponent` implements `IPhysicsComponent` and exposes `GetPhysicsObjectById`, `GetPhysicsObjectByName` and `GetAllPhysicsObjects` (`Components/PrimitiveComponent.h`); `FHitResult::PhysicsObject` and `PhysicsObjectOwner` (`Engine/HitResult.h`) identify what a query hit when no actor owns it.

## Network Physics

Physics simulates on the server. Hit and overlap events fire wherever the simulation runs, so clients see nothing unless the actor also simulates locally or you replicate the result.

- `AActor::SetPhysicsReplicationMode(EPhysicsReplicationMode)` / `GetPhysicsReplicationMode()` (`GameFramework/Actor.h`) select `Default`, `PredictiveInterpolation`, `Resimulation` or `None` (`Engine/EngineTypes.h`).
- `Resimulation` requires Project Settings > Physics > Physics Prediction (`UPhysicsSettings::PhysicsPrediction`); `PredictiveInterpolation` runs without it but works best with it enabled (`Engine/EngineTypes.h`).
- `UNetworkPhysicsComponent` (`Engine/Public/Physics/NetworkPhysicsComponent.h`) records input and state history on the physics thread so the client can resimulate from a corrected past state.
- Transform sync for non-predicted actors still rides on `bReplicateMovement` / `FRepMovement`.

This skill lists the modes and their prerequisites, not a rule for choosing one: read the comment on each `EPhysicsReplicationMode` value in the project's `Engine/EngineTypes.h`, pick the mode that fits the actor, and give the choice and its reason in your result. Replication rules, conditions and RPC design belong to `ue-networking-replication`.

## Module Dependencies

```csharp
// MyGame.Build.cs
PublicDependencyModuleNames.AddRange(new string[] {
	"Core", "CoreUObject",
	"Engine",       // UPrimitiveComponent, FHitResult, UWorld queries, UCollisionProfile
	"PhysicsCore",  // FCollisionShape, UPhysicalMaterial, FBodyInstanceCore, ECollisionTraceFlag, EPhysicalSurface
});   // most gameplay code needs only these
// Add "Chaos" only for Chaos:: types; "GeometryCollectionEngine"/"FieldSystemEngine" for destruction.
```

## Deprecated - do not use

As of 5.8. To check a row in the project's engine, search the named header for the old symbol and its `UE_DEPRECATED(<version>)` marker.

| Do not emit | Use in 5.8 | Source |
|---|---|---|
| `Hit.Actor` | `Hit.GetActor()` / `Hit.GetHitObjectHandle()` | no `Actor` member; `HitObjectHandle` in `Engine/HitResult.h` |
| `Comp->bGenerateOverlapEvents = true` | `Comp->SetGenerateOverlapEvents(true)` | private field, `Components/PrimitiveComponent.h` |
| `Params.GetIgnoredActors()` | `Params.GetIgnoredSourceObjects()` | `UE_DEPRECATED(5.5)` in `CollisionQueryParams.h` |
| `Params.ClearIgnoredActors()` | `Params.ClearIgnoredSourceObjects()` | `UE_DEPRECATED(5.5)` in `CollisionQueryParams.h` |
| `ObjParams.ObjectTypesToQuery` | `GetObjectTypesToQuery()` / `SetObjectTypesToQuery()` | `UE_DEPRECATED(5.8)` in `CollisionQueryParams.h` |
| `GetAllObjectsQueryFlag()`, `GetQueryBitfield()` | the `...64()` forms | `UE_DEPRECATED(5.8)` in `CollisionQueryParams.h` |
| `Constraint->SetAngularVelocityDrive(bSwing, bTwist)` | `SetAngularVelocityDriveTwistAndSwing(bTwist, bSwing)` - argument order is swapped | `DeprecatedFunction` meta, `PhysicsEngine/PhysicsConstraintComponent.h` |
| `PhysMat->DestructibleDamageThresholdScale` | Geometry Collection damage thresholds | renamed `_DEPRECATED`, `UE_DEPRECATED(5.3)` in `PhysicalMaterials/PhysicalMaterial.h` |
| `FChaosQueryFilterData` / `FQueryFilterData` | `ChaosInterface::FSceneQueryCommonParams` | `UE_DEPRECATED(5.8)` in `PhysicsInterfaceTypesCore.h` / `ChaosInterfaceWrapperCore.h` |
| `ICollisionQueryFilterCallbackBase` | `ICollisionQueryFilterCallback` | `UE_DEPRECATED(5.8)` in `CollisionQueryFilterCallbackCore.h` |
| `GetQueryFilterData()` / `GetSimulationFilterData()` | `GetCombinedShapeFilterData()` | `UE_DEPRECATED(5.7)` in `ChaosInterfaceWrapperCore.h` |
| `BodySetup->ChaosTriMeshes` | `BodySetup->TriMeshGeometries` | `UE_DEPRECATED(5.4)` in `PhysicsEngine/BodySetup.h` |
| PhysX types (`PxRigidActor`, `PxScene`, `PhysX` module) | Chaos equivalents | no PhysX module ships in 5.8 |

## Common Mistakes

One-sided overlap flags, a missing `SetNotifyRigidBodyCollision`, profile order and mixed channel families are steps 2 to 6 of the ordered checklist (see Context). Below is only what it does not hold.

**`UFUNCTION()` on an out-of-line definition:** the Unreal Header Tool (UHT) only reads headers, so a `UFUNCTION()` written above `void AMyPickup::OnHit` in the `.cpp` generates no reflection data and `AddDynamic` silently binds nothing. Declare the handler inside the class body with `UFUNCTION()`; define it plainly in the `.cpp`.

**Handler signature drift:** `AddDynamic` matches the delegate exactly. A missing `int32 OtherBodyIndex` or a `FHitResult` taken by value will not compile, and a stale copy of an old signature will not bind.

**`bTraceComplex = true` by default:** per-triangle queries are several times the cost of the simple hull and skip simple-only bodies. Enable it only where triangle accuracy matters.

**`SetPhysicsLinearVelocity` as a movement API:** it overwrites the solver's velocity every call and fights contacts. Use `AddForce` / `AddImpulse` unless you are deliberately teleporting velocity.

**Fast bodies tunnelling:** enable `SetUseCCD(true)` on the body, or substepping project-wide, rather than shrinking the timestep globally.

## Related Skills

- `ue-build-verify` - builds the project and runs its automation tests
- `ue-project-context` - creates `.agents/ue-project-context.md`, which the Context section reads
- `ue-module-build-system` — Build.cs dependency lists for the modules in Module Dependencies
- `ue-actor-component-architecture` — component creation, attachment, registration and lifecycle for shape and mesh components
- `ue-character-movement` — `UCharacterMovementComponent` floor checks, capsule sweeps and step-up logic
- `ue-networking-replication` — `DOREPLIFETIME`, replication conditions and RPCs for anything you send about a physics result
- `ue-ai-navigation` — perception traces, navmesh queries and `UNavigationSystemV1`
- `ue-procedural-generation` — collision setup on runtime-generated meshes
- Also relevant: `ue-testing-debugging`, `ue-gameplay-framework`, `ue-mover`
