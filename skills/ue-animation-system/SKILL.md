---
name: ue-animation-system
description: "Use when writing or debugging Unreal Engine animation C++: AnimInstance subclasses, thread-safe update, FAnimInstanceProxy, montage playback and delegates, anim notifies, animation curves, blend spaces, anim state machines, linked anim layers, root motion. Also use when the user mentions 'UAnimInstance', 'NativeUpdateAnimation', 'NativeThreadSafeUpdateAnimation', 'Montage_Play', 'OnMontageEnded', 'UAnimNotify', 'UAnimNotifyState', 'branching point', 'GetCurveValue', 'blend space', 'AnimGraph', 'LinkAnimClassLayers', 'motion matching', 'motion warping', 'root motion'. Motion matching and motion warping get plugin entry types only. For movement and RootMotionSource, see ue-character-movement; for montage-driven abilities, see ue-gameplay-abilities."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Animation System

Goal: write or fix Unreal Engine animation C++ that compiles against the project's own engine headers, reads gameplay state only on the game thread, and uses no deprecated API.

**Version rule.** The headers of the project's engine install are the source of truth. Signatures here were checked on UE 5.8 and are cited by header path and symbol name. Read the project's engine version from `EngineAssociation` in the `.uproject`. If it is not 5.8, or a signature does not match, search the named header for the symbol, follow the header and name the difference in your report.

Covers the runtime animation path in the `Engine` module and names the 5.8 animation plugins. Build.cs: `Engine` for everything under `Runtime/Engine/Classes/Animation`, `AnimGraphRuntime` for the helper anim nodes such as `FAnimNode_LayeredBoneBlend`; plugin modules are in the plugin table.

## Context

Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, GAS/networking setup). If it is missing, read the `.uproject` (engine version, plugins) and the module's `Build.cs` and headers (module name, dependencies, the `*_API` macro) instead.

You write the C++. Blend spaces, state machines, AnimGraph nodes, slots and anim layer interfaces are binary editor assets that you cannot create or read as text: give the setup they need as a checklist for a person to do in the editor, and never report it as done. Names that C++ passes to the engine (state machine, state, transition, slot, notify, curve, montage section) must match the existing assets: take them from the project context file or existing code, or ask, and list each unconfirmed name in your report.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code. Ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue.

Terms: an AnimInstance updates the variables an Animation Blueprint's AnimGraph reads. A montage is an animation asset played on demand from code, with named sections. A notify is an event placed on an animation timeline; a notify state covers a duration; a branching point is a montage notify fired as it is encountered, not queued. A slot is a named AnimGraph node where montages play. A linked anim layer is a part of the AnimGraph that another AnimInstance class supplies. GAS is the Gameplay Ability System; UAF is the Unreal Animation Framework.

## Done When

Every check below holds, and the report holds the editor checklist and each unconfirmed asset name.

1. Read the engine version and the project context. Check: you can name the engine version, the module and its `*_API` macro.
2. Find the section in the table below and write the C++. Check: each engine signature you override or call matches the project's header.
3. Build with the `ue-build-verify` skill if you have it, else with the build command of the project context file or the project's build script. Check: the module builds, with every module you added to `Build.cs`.
4. Search the changed code for the left column of "Deprecated - do not use" and walk "Common Mistakes" as a checklist. Check: no hit.
5. Run it if you can. Check: you saw the behavior (for example a log line in the montage end callback, the notify or the bound transition), or the report says "not run" and lists what a person must check in the editor.

Blocked: if the same build error survives 3 fix attempts, or you cannot build at all, stop. Report the error text, the header you checked and what you tried to whoever gave you the task.

| Request is about… | Go to |
|---|---|
| AnimInstance subclass, thread-safe update, proxy | [AnimInstance and Proxy](#animinstance-and-proxy) |
| Playing/stopping montages, section jumps, end callbacks | [Montages](#montages) |
| Notifies, notify states, branching points, notify timing | [Anim Notifies](#anim-notifies) |
| Curve values, morph targets, curve metadata | [Animation Curves](#animation-curves) |
| Blend spaces, state machines, aim offsets, layered blends | [Blend Spaces and State Machines](#blend-spaces-and-state-machines) |
| Linked anim layers, per-mode locomotion swapping | [Linked Anim Graphs and Layers](#linked-anim-graphs-and-layers) |
| Root motion extraction and modes | [Root Motion](#root-motion) |
| Motion matching, warping, IK Rig, Control Rig, deformers (entry types only) | [5.8 Animation Plugins](#58-animation-plugins) |

## AnimInstance and Proxy

`UAnimInstance` (`Animation/AnimInstance.h`) runs in two phases. Game thread: `NativeUpdateAnimation` - safe to read gameplay state. Worker thread: `NativeThreadSafeUpdateAnimation` and blend-tree evaluation. Cache gameplay reads on the game thread; read only those cached values on the worker thread.

Choose the smallest mechanism that fits, and say in your report which one you chose:

1. Default: write the AnimGraph variables in `NativeUpdateAnimation` only ([example](references/locomotion-setup.md#1-the-locomotion-animinstance)).
2. Add `NativeThreadSafeUpdateAnimation` when the derivation must run off the game thread, for example when a profile shows game-thread animation cost.
3. Add a custom `FAnimInstanceProxy` only when members cached in `NativeUpdateAnimation` do not suffice.

The example after the signatures shows 2 and 3 together: the proxy copies `Velocity` and `bIsFalling` on the game thread, and the worker thread derives `Speed` and `bIsInAir`.

Virtuals (`AnimInstance.h`; the last two are protected):

```cpp
virtual void NativeInitializeAnimation();
virtual void NativeUpdateAnimation(float DeltaSeconds);
virtual void NativeThreadSafeUpdateAnimation(float DeltaSeconds);
virtual void NativePostEvaluateAnimation();
virtual void NativeUninitializeAnimation();
virtual void NativeBeginPlay();
virtual FAnimInstanceProxy* CreateAnimInstanceProxy();               // protected
virtual void DestroyAnimInstanceProxy(FAnimInstanceProxy* InProxy);  // protected
```

`FAnimInstanceProxy` (`Public/Animation/AnimInstanceProxy.h`) is the worker-thread data container. Its override points are **protected**:

```cpp
virtual void Initialize(UAnimInstance* InAnimInstance);
virtual void PreUpdate(UAnimInstance* InAnimInstance, float DeltaSeconds);
virtual void Update(float DeltaSeconds) {}
virtual bool Evaluate(FPoseContext& Output) { return false; }
virtual void PostUpdate(UAnimInstance* InAnimInstance) const;
virtual void Uninitialize(UAnimInstance* InAnimInstance);
```

Reach the proxy with the protected templates `GetProxyOnGameThread<T>()` and `GetProxyOnAnyThread<T>()`.

```cpp
// MyAnimInstance.h
#pragma once

#include "CoreMinimal.h"
#include "Animation/AnimInstance.h"
#include "Animation/AnimInstanceProxy.h"
#include "MyAnimInstance.generated.h"

USTRUCT()
struct FMyAnimInstanceProxy : public FAnimInstanceProxy
{
    GENERATED_BODY()

    FMyAnimInstanceProxy() = default;
    explicit FMyAnimInstanceProxy(UAnimInstance* InAnimInstance)
        : FAnimInstanceProxy(InAnimInstance) {}

    // Written on the game thread in PreUpdate, read on the worker thread.
    FVector Velocity = FVector::ZeroVector;
    bool bIsFalling = false;

protected:
    virtual void PreUpdate(UAnimInstance* InAnimInstance, float DeltaSeconds) override;
};

UCLASS()
class MYGAME_API UMyAnimInstance : public UAnimInstance
{
    GENERATED_BODY()

public:
    virtual void NativeThreadSafeUpdateAnimation(float DeltaSeconds) override;

protected:
    virtual FAnimInstanceProxy* CreateAnimInstanceProxy() override;
    virtual void DestroyAnimInstanceProxy(FAnimInstanceProxy* InProxy) override;

    UPROPERTY(Transient, BlueprintReadOnly, Category = "Locomotion")
    float Speed = 0.f;

    UPROPERTY(Transient, BlueprintReadOnly, Category = "Locomotion")
    bool bIsInAir = false;
};
```

```cpp
// MyAnimInstance.cpp
#include "MyAnimInstance.h"
#include "GameFramework/Character.h"
#include "GameFramework/CharacterMovementComponent.h"

void FMyAnimInstanceProxy::PreUpdate(UAnimInstance* InAnimInstance, float DeltaSeconds)
{
    FAnimInstanceProxy::PreUpdate(InAnimInstance, DeltaSeconds);

    // Game thread: safe to touch the owning actor here.
    if (const ACharacter* Character = Cast<ACharacter>(InAnimInstance->TryGetPawnOwner()))
    {
        const UCharacterMovementComponent* Movement = Character->GetCharacterMovement();
        Velocity = Movement->Velocity;
        bIsFalling = Movement->IsFalling();
    }
}

FAnimInstanceProxy* UMyAnimInstance::CreateAnimInstanceProxy()
{
    return new FMyAnimInstanceProxy(this);
}

void UMyAnimInstance::DestroyAnimInstanceProxy(FAnimInstanceProxy* InProxy)
{
    delete InProxy;
}

void UMyAnimInstance::NativeThreadSafeUpdateAnimation(float DeltaSeconds)
{
    Super::NativeThreadSafeUpdateAnimation(DeltaSeconds);

    // Worker thread: read the proxy, never the owning actor. This runs before the
    // proxy's Update(), so read what PreUpdate wrote, not what Update derives.
    const FMyAnimInstanceProxy& Proxy = GetProxyOnAnyThread<FMyAnimInstanceProxy>();
    Speed = Proxy.Velocity.Size2D();
    bIsInAir = Proxy.bIsFalling;
}
```

Query pending-update state with `NeedsUpdate()` (`AnimInstance.h`); the `bNeedsUpdate` member is deprecated.

## Montages

Play first, check the return value, then bind the delegates ([Common Mistakes](#common-mistakes)). Source: `Animation/AnimInstance.h`, `Animation/AnimMontage.h`. Signatures (`AnimInstance.h`):

```cpp
float Montage_Play(UAnimMontage* MontageToPlay, float InPlayRate = 1.f,
    EMontagePlayReturnType ReturnValueType = EMontagePlayReturnType::MontageLength,
    float InTimeToStartMontageAt = 0.f, bool bStopAllMontages = true);
// Same trailing params; override the asset's blend-in (FMontageBlendSettings adds BlendProfile and
// BlendMode, e.g. EMontageBlendMode::Inertialization)
float Montage_PlayWithBlendIn(UAnimMontage* MontageToPlay, const FAlphaBlendArgs& BlendIn, ...);
float Montage_PlayWithBlendSettings(UAnimMontage* MontageToPlay, const FMontageBlendSettings& BlendInSettings, ...);
void  Montage_Stop(float InBlendOutTime, const UAnimMontage* Montage = NULL);
void  Montage_Pause(const UAnimMontage* Montage = NULL);
void  Montage_Resume(const UAnimMontage* Montage);
void  Montage_JumpToSection(FName SectionName, const UAnimMontage* Montage = NULL);
void  Montage_SetNextSection(FName SectionNameToChange, FName NextSection,
          const UAnimMontage* Montage = NULL);
void  Montage_SetPlayRate(const UAnimMontage* Montage, float NewPlayRate = 1.f);
bool  Montage_IsPlaying(const UAnimMontage* Montage) const;
bool  Montage_IsActive(const UAnimMontage* Montage) const;
bool  Montage_GetIsStopped(const UAnimMontage* Montage) const;
float Montage_GetPosition(const UAnimMontage* Montage) const;
void  Montage_SetPosition(const UAnimMontage* Montage, float NewPosition);
float Montage_GetBlendTime(const UAnimMontage* Montage) const;
float Montage_GetPlayRate(const UAnimMontage* Montage) const;
FName Montage_GetCurrentSection(const UAnimMontage* Montage = NULL) const;
void  Montage_SetEndDelegate(FOnMontageEnded& InOnMontageEnded, UAnimMontage* Montage = NULL);
void  Montage_SetBlendingOutDelegate(FOnMontageBlendingOutStarted& InOnMontageBlendingOut,
          UAnimMontage* Montage = NULL);
```

`EMontagePlayReturnType` (`AnimInstance.h`) is `MontageLength` or `Duration`. Once blend-out starts, `Montage_IsPlaying` and `Montage_IsActive` return false and `Montage_GetIsStopped` returns true, even though the pose is still blending (`Stop()` removes the instance from `ActiveMontagesMap`, `AnimInstance.cpp`). Use `OnMontageBlendingOut` / `Montage_SetBlendingOutDelegate` for blend-out start and `OnMontageEnded` for the end. Delegate types (`AnimInstance.h`) are single-cast:

```cpp
DECLARE_DELEGATE_TwoParams(FOnMontageEnded, UAnimMontage*, bool /*bInterrupted*/)
DECLARE_DELEGATE_TwoParams(FOnMontageBlendingOutStarted, UAnimMontage*, bool /*bInterrupted*/)
```

For broadcast, use the dynamic multicast members `OnMontageStarted`, `OnMontageEnded` and `OnMontageBlendingOut`.

```cpp
void UMyWeaponComponent::PlayAttackMontage(USkeletalMeshComponent* Mesh, UAnimMontage* Montage)
{
    UAnimInstance* AnimInst = Mesh ? Mesh->GetAnimInstance() : nullptr;
    if (!AnimInst || !Montage)
    {
        return;
    }

    // Play FIRST: the delegate setters resolve the active montage instance,
    // which does not exist until Montage_Play has created it.
    if (AnimInst->Montage_Play(Montage) <= 0.f)
    {
        return;
    }

    FOnMontageEnded EndDelegate;
    EndDelegate.BindUObject(this, &UMyWeaponComponent::OnAttackEnded);
    AnimInst->Montage_SetEndDelegate(EndDelegate, Montage);

    FOnMontageBlendingOutStarted BlendOutDelegate;
    BlendOutDelegate.BindUObject(this, &UMyWeaponComponent::OnAttackBlendingOut);
    AnimInst->Montage_SetBlendingOutDelegate(BlendOutDelegate, Montage);
}

void UMyWeaponComponent::OnAttackEnded(UAnimMontage* Montage, bool bInterrupted) {}
void UMyWeaponComponent::OnAttackBlendingOut(UAnimMontage* Montage, bool bInterrupted) {}
```

`USkeletalMeshComponent` (`Components/SkeletalMeshComponent.h`):

```cpp
UAnimInstance* GetAnimInstance() const;
void PlayAnimation(class UAnimationAsset* NewAnimToPlay, bool bLooping);
virtual void SetAnimInstanceClass(class UClass* NewClass);
void SetAnimationMode(EAnimationMode::Type InAnimationMode,
    bool bForceInitAnimScriptInstance = true);
```

`PlayAnimation` puts the component in single-node mode; `SetAnimInstanceClass` puts it in Animation Blueprint mode. Mixing both on one component silently drops one of them.

Multiplayer: with GAS, drive montages through `UAbilityTask_PlayMontageAndWait::CreatePlayMontageAndWaitProxy` (`GameplayAbilities/Public/Abilities/Tasks/AbilityTask_PlayMontageAndWait.h`) - see `ue-gameplay-abilities`. Without GAS, replicate the montage choice yourself (a replicated property with an `OnRep_` function, or a multicast RPC; see `ue-networking-replication`) and call `Montage_Play` from the replication callback; never call it independently per net role.

## Anim Notifies

A notify object is shared by every character that plays the animation, so keep no per-character state on it. Override the native virtuals: `Notify` on `UAnimNotify`; `NotifyBegin`, `NotifyTick` and `NotifyEnd` on `UAnimNotifyState`; `BranchingPointNotify` for a branching point. Never override a `Received_*` event in C++ ([Common Mistakes](#common-mistakes)). The exact signatures and `GetNotifyName` are in [references/anim-notify-reference.md](references/anim-notify-reference.md#class-hierarchy) (headers `Animation/AnimNotifies/AnimNotify.h`, `AnimNotifyState.h`).

Montage notify timing is per event: `FAnimNotifyEvent::MontageTickType` (`Public/Animation/AnimTypes.h`) is `Queued` or `BranchingPoint`. Only a branching point may change sections or montage position; a native notify forces that path with `bIsNativeBranchingPoint = true` in its constructor. Details: [Timing](references/anim-notify-reference.md#timing-queued-vs-branching-point).

Bind named montage notifies from outside the AnimInstance with `OnPlayMontageNotifyBegin` / `OnPlayMontageNotifyEnd` (`AnimInstance.h`, type `FPlayMontageAnimNotifyDelegate`).

The reference also holds the built-in notify catalog, 4 complete notify examples and the `FAnimNotifyEvent` fields.

## Animation Curves

Curves are addressed by `FName` in 5.8 - no smart names, no curve UIDs, no mapping lookups.

```cpp
// UAnimInstance (AnimInstance.h)
float GetCurveValue(FName CurveName) const;
bool  GetCurveValue(FName CurveName, float& OutValue) const;
bool  GetCurveValueWithDefault(FName CurveName, float DefaultValue, float& OutValue) const;
void  SetMorphTarget(FName MorphTargetName, float Value);

// USkeletalMeshComponent (SkeletalMeshComponent.h)
bool GetCurveValue(FName CurveName, float DefaultValue, float& Value) const;
const FBlendedHeapCurve& GetAnimCurves() const;
```

Per-curve flags (does the curve drive a material or a morph target) live in `CurveMetaData` on the skeleton (`Animation/Skeleton.h`): `GetCurveMetaData(FName)`, `AddCurveMetaData(FName CurveName, bool bTransact = true)`, `GetCurveMetaDataNames(TArray<FName>& OutNames)`, `SetCurveMetaDataMorphTarget(FName CurveName, bool bOverrideMorphTarget)`.

## Blend Spaces and State Machines

Blend spaces and state machines are editor assets sampled by AnimGraph nodes. C++ drives them through `UPROPERTY` members the AnimGraph reads, and binds to a state machine by name. The asset classes are `UBlendSpace` (two axes), `UBlendSpace1D` (one axis) and `UAimOffsetBlendSpace` (additive aim poses over a base pose); the class table and the `FInterpolationParameter` axis smoothing fields are in [references/locomotion-setup.md section 2](references/locomotion-setup.md#2-blend-spaces); the same file has the full state machine, layered-blend-per-bone and aim-offset setup.

Bind native C++ to a compiled state machine from `NativeInitializeAnimation` (`AnimInstance.h`). The machine, state and transition names below are examples: use the names of the project's own graph.

```cpp
// CanStartMoving() and OnLandEntered() are members of UMyAnimInstance.
AddNativeTransitionBinding(FName("LocomotionSM"), FName("Idle"), FName("Move"),
    FCanTakeTransition::CreateUObject(this, &UMyAnimInstance::CanStartMoving),
    FName("IdleToMoving"));

AddNativeStateEntryBinding(FName("LocomotionSM"), FName("Land"),
    FOnGraphStateChanged::CreateUObject(this, &UMyAnimInstance::OnLandEntered));
```

Delegate types `FCanTakeTransition` and `FOnGraphStateChanged`: [locomotion section 1](references/locomotion-setup.md#1-the-locomotion-animinstance). Runtime queries `GetStateMachineIndex`, `GetStateMachineInstanceFromName` and `GetInstanceStateWeight`: [locomotion section 3](references/locomotion-setup.md#3-state-machine).

## Linked Anim Graphs and Layers

Give each locomotion mode its own AnimInstance class behind an anim layer interface and swap the class, instead of growing one state machine. The setup steps (interface, layer classes, blending the swap) are in [references/locomotion-setup.md section 5](references/locomotion-setup.md#5-modular-locomotion-with-linked-anim-layers). Source: `Animation/AnimNode_LinkedAnimGraph.h`, `Animation/AnimNode_LinkedAnimLayer.h`.

```cpp
// UAnimInstance (AnimInstance.h). USkeletalMeshComponent also has LinkAnimClassLayers,
// UnlinkAnimClassLayers and GetLinkedAnimGraphInstanceByTag.
virtual void LinkAnimClassLayers(TSubclassOf<UAnimInstance> InClass);
virtual void UnlinkAnimClassLayers(TSubclassOf<UAnimInstance> InClass);
UAnimInstance* GetLinkedAnimLayerInstanceByClass(TSubclassOf<UAnimInstance> InClass,
    bool bCheckForChildClass = false) const;
void LinkAnimGraphByTag(FName InTag, TSubclassOf<UAnimInstance> InClass);
UAnimInstance* GetLinkedAnimGraphInstanceByTag(FName InTag) const;
```

`LinkAnimClassLayers(nullptr)` restores the default layer implementations; `UnlinkAnimClassLayers` unlinks only the layers that class provides. `SetUseMainInstanceMontageEvaluationData(bool bSet)` makes linked layers share the main instance's montage evaluation. Notify flow across linked instances is in [references/anim-notify-reference.md](references/anim-notify-reference.md#notifies-across-linked-instances).

## Root Motion

Montage root motion and `RootMotionSource` are separate systems: the montage path feeds the pose-derived delta into the movement component, while `RootMotionSource` applies scripted movement with no animation attached. The setup steps for a locomotion AnimInstance are in [references/locomotion-setup.md section 6](references/locomotion-setup.md#6-root-motion). The movement component that applies the root motion belongs to `ue-character-movement`; a project on the Mover plugin uses `ue-mover` instead.

`ERootMotionMode::Type` (`Animation/AnimEnums.h`) has 4 modes, listed with the header's descriptions in section 6 of the reference. For networked multiplayer the header marks `RootMotionFromMontagesOnly` as suitable and `RootMotionFromEverything` as unsuitable.

```cpp
// AnimInstance.h
TEnumAsByte<ERootMotionMode::Type> RootMotionMode;   // UPROPERTY(EditDefaultsOnly)
void SetRootMotionMode(TEnumAsByte<ERootMotionMode::Type> Value);
FRootMotionMovementParams ConsumeExtractedRootMotion(float Alpha);

// Suppress root motion for part of a montage (AnimMontage.h)
if (FAnimMontageInstance* Inst = AnimInst->GetActiveInstanceForMontage(Montage))
{
    Inst->PushDisableRootMotion();
    // ... later ...
    Inst->PopDisableRootMotion();
}
```

Networked prediction, correction and `bAllowPhysicsRotationDuringAnimRootMotion` (`GameFramework/CharacterMovementComponent.h`) belong to `ue-character-movement`.

## 5.8 Animation Plugins

This skill only names these plugins and their entry types, not how to use them. For usage, read the plugin's headers and Epic's documentation for the project's engine version, and say in your report that this skill did not cover it. Maturity labels are as of 5.8: confirm one before you rely on it.

Each is disabled by default in the .uproject unless noted; add the module to Build.cs when you use its types.

| Plugin / module | 5.8 maturity | Key types and headers |
|---|---|---|
| `PoseSearch` | production | `FAnimNode_MotionMatching` (`PoseSearch/AnimNode_MotionMatching.h`), `UPoseSearchDatabase` (`PoseSearch/PoseSearchDatabase.h`); trajectories are `FTransformTrajectorySample` (`Runtime/Engine/Public/Animation/TrajectoryTypes.h`) |
| `Chooser` | production | `UChooserTable` (`Chooser.h`), `UChooserFunctionLibrary` (`ChooserFunctionLibrary.h`) - data-driven asset selection, commonly feeding motion matching |
| `MotionWarping` | Beta in 5.8 | `UMotionWarpingComponent` (`MotionWarpingComponent.h`), `URootMotionModifier` (`RootMotionModifier.h`); rotation offsets use `AdditionalRotationOffset` (`RootMotionModifier.h`) |
| `IKRig` | production, enabled by default | `UIKRigDefinition` (`Rig/IKRigDefinition.h`), `UIKRetargeter` (`Retargeter/IKRetargeter.h`) - runtime IK solving and animation retargeting |
| `ControlRig` | production, enabled by default | `UControlRig` (`ControlRig.h`), `FAnimNode_ControlRig` (`AnimNode_ControlRig.h`) - procedural rigs evaluated inside the AnimGraph |
| `BlendStack` | production | `FAnimNode_BlendStack` and `FAnimNode_BlendStack_Standalone` (`BlendStack/AnimNode_BlendStack.h`) - the blend stack motion matching is built on |
| `OptimusCore` (Deformer Graph) | Beta in 5.8 | `UOptimusDeformer` (`OptimusDeformer.h`) - GPU mesh deformation graphs |
| `UAF` | Experimental in 5.8 | `Plugins/Experimental/UAF/UAF`, module `UAF`: `UUAFRigVMAsset` (`AnimNextRigVMAsset.h`), `UUAFComponent` (`Component/AnimNextComponent.h`) - the successor animation framework |

## Deprecated - do not use

As of UE 5.8. On another version, search the named header for `UE_DEPRECATED` to confirm a row.

| Do not emit | Use in 5.8 | Source |
|---|---|---|
| `FSmartName`, `FSmartNameMapping`, `FSmartNameContainer` | plain `FName` curve names | `UE_DEPRECATED(5.8)` in `Animation/SmartName.h` |
| Skeleton smart-name curve tables | `CurveMetaData` accessors on `USkeleton` | `UE_DEPRECATED(5.7)` in `Animation/Skeleton.h` |
| `AnimCurveUID` | `FName` curve names | `UE_DEPRECATED(5.7)` in `Animation/Skeleton.h` |
| `UAnimInstance::bNeedsUpdate` | `NeedsUpdate()` | `UE_DEPRECATED(5.7)` in `Animation/AnimInstance.h` |
| `USkeletalMeshComponent::SetAnimClass` | `SetAnimInstanceClass` | `UE_DEPRECATED(5.5)` in `Components/SkeletalMeshComponent.h` |
| `USkeletalMeshComponent::AnimCurves` member | `GetAnimCurves()` / `GetCurveValue()` | `UE_DEPRECATED(5.6)` in `Components/SkeletalMeshComponent.h` |
| `UAnimSequence::RetargetSourceAsset` member | `GetRetargetSourceAsset` / `SetRetargetSourceAsset` | `UE_DEPRECATED(5.5)` in `Animation/AnimSequence.h` |
| `FTrajectorySample` | `FTransformTrajectorySample` | `UE_DEPRECATED(5.6)` in `Public/Animation/MotionTrajectoryTypes.h` |
| `FPoseSearchQueryTrajectorySample` | `FTransformTrajectorySample` | `UE_DEPRECATED(5.6)` in `PoseSearch/PoseSearchTrajectoryTypes.h` |
| `FPoseSearchDatabaseSequence`, `FPoseSearchDatabaseBlendSpace` | `FPoseSearchDatabaseAnimationAsset` | `UE_DEPRECATED(5.7)` in `PoseSearch/PoseSearchDatabase.h` |
| `EMotionWarpRotationType::OppositeDefault` / `OppositeFacing` | `AdditionalRotationOffset` | `UE_DEPRECATED(5.8)` in `MotionWarping/RootMotionModifier.h` |
| `FAnimInstanceProxy::GetSlotInertializationRequest` | `GetSlotInertializationRequestData` | `UE_DEPRECATED(5.5)` in `Public/Animation/AnimInstanceProxy.h` |
| `SetSubInstanceClassByTag`, `GetSubInstanceByTag` | `LinkAnimGraphByTag`, `GetLinkedAnimGraphInstanceByTag` | `UE_DEPRECATED(4.24)` in `Animation/AnimInstance.h` |
| `SetLayerOverlay`, `ClearLayerOverlay` | `LinkAnimClassLayers`, `UnlinkAnimClassLayers` | `UE_DEPRECATED(4.24)` in `Animation/AnimInstance.h` |
| `GetLayerSubInstanceByClass` | `GetLinkedAnimLayerInstanceByClass` | `UE_DEPRECATED(4.24)` in `Animation/AnimInstance.h` |

## Common Mistakes

**Touching the owning actor in `NativeThreadSafeUpdateAnimation`:** that function runs on a worker thread, so `TryGetPawnOwner()`, component queries and traces are unsafe there. Cache what you need in `NativeUpdateAnimation` or in `FAnimInstanceProxy::PreUpdate`, and read only those members on the worker thread.

**Binding montage delegates before `Montage_Play`:** `Montage_SetEndDelegate` and `Montage_SetBlendingOutDelegate` resolve the active montage instance, which does not exist yet. Call `Montage_Play` first, check the return value is greater than zero, then bind.

**Overriding `Received_Notify` in C++:** it is a `BlueprintImplementableEvent`. Override `Notify(USkeletalMeshComponent*, UAnimSequenceBase*, const FAnimNotifyEventReference&)` instead.

**Jumping sections from a queued notify:** queued notifies fire after the evaluation phase, so `Montage_JumpToSection` from one lands a frame late. Set `bIsNativeBranchingPoint = true` and override `BranchingPointNotify` for section control.

**Looking curves up by smart name or UID:** `FSmartName`, `FSmartNameMapping` and `AnimCurveUID` are deprecated. Pass `FName` to `GetCurveValue` and keep per-curve flags in `CurveMetaData`.

**Declaring a proxy override public:** `Initialize`, `PreUpdate`, `Update`, `Evaluate` and `PostUpdate` are protected on `FAnimInstanceProxy`, and so are `CreateAnimInstanceProxy` / `DestroyAnimInstanceProxy` on `UAnimInstance`. Keep the access level or the override will not compile.

**Skipping the base call:** every `Native*` override calls its `Super::` form, and every proxy override calls `FAnimInstanceProxy::<Name>`; the base implementations drive montage ticking, notify queues and proxy bookkeeping.

## Related Skills

- `ue-character-movement` - `UCharacterMovementComponent`, `RootMotionSource`, networked root motion prediction and correction.
- `ue-gameplay-abilities` - `UAbilityTask_PlayMontageAndWait`, GAS montage replication, ability-driven animation.
- `ue-actor-component-architecture` - `USkeletalMeshComponent` setup, attachment, component tick ordering.
- `ue-sequencer-cinematics` - Level Sequence animation tracks and cinematic playback on skeletal meshes.
- `ue-mass-entity` - crowd-scale animation through Mass representation instead of per-actor AnimInstances.
- `ue-cpp-foundations` - delegate binding, `UPROPERTY`/`UFUNCTION` specifiers, `TObjectPtr`.
- `ue-niagara-effects` - Niagara systems spawned from notifies and skeletal mesh data interfaces.
- `ue-audio-system` - footstep and impact sounds that notifies play (`UAnimNotify_PlaySound`, Pattern 1 of the notify reference); attenuation and concurrency of those sounds.
- `ue-mover` - the Mover plugin, which replaces `UCharacterMovementComponent` as the component that applies root motion in projects that use it.
- `ue-build-verify` - the build and automation-test loop for step 3 of "Done When".
- `ue-networking-replication` - replicated properties and multicast RPCs that carry a montage choice to clients when the project does not use GAS.
