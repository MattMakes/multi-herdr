---
name: ue-input-system
description: "Use when wiring player input in Unreal C++ with Enhanced Input — input actions, mapping contexts, triggers, modifiers, binding handlers and runtime key rebinding. Also use when the user mentions 'Enhanced Input', 'UInputAction', 'UInputMappingContext', 'AddMappingContext', 'BindAction', 'SetupPlayerInputComponent', 'ETriggerEvent', 'input trigger', 'input modifier', 'SwizzleAxis', 'dead zone', 'WASD', 'gamepad', 'key rebinding', 'UEnhancedInputUserSettings' or 'input mapping priority'. For UI input modes and CommonUI routing, see ue-ui-umg-slate; for PlayerController/Pawn possession, see ue-gameplay-framework."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Input System

Goal: the mapping context is applied and each bound handler fires on the intended trigger event, with no API that is deprecated in the project's engine.

Written against **UE 5.8**. The project's own engine headers are the authority. Read the project's engine version first (the `.uproject`, or `.agents/ue-project-context.md`). Where it is not 5.8, open the header that this skill names, under `Engine/Plugins/EnhancedInput`, and trust it over this text.

Enhanced Input is the engine's only supported input path. It lives in the `EnhancedInput` plugin (enabled by default in 5.8). The runtime pieces are `UEnhancedPlayerInput`, `UEnhancedInputComponent`, `UEnhancedInputLocalPlayerSubsystem`, the data assets `UInputAction` and `UInputMappingContext` (IMC), and `UEnhancedInputUserSettings` for player rebinding.

## Done when

1. The module builds with the dependencies of [Setup](#setup). `ue-build-verify` owns the build steps.
2. The change uses nothing from the [Deprecated](#deprecated--do-not-use) table.
3. Every `UInputAction` and IMC pointer that the code reads is assigned, or your result lists each asset still to create ([Input Assets](#input-assets)).
4. In Play In Editor (PIE), the context is listed at the expected priority and the action reaches `Triggered` on the key press ([Debugging](#debugging)).

If you cannot run the editor for check 4, inject the input in an automation test with `InjectInputForAction` (`ue-testing-debugging`), or report check 4 as "not verified" with the manual steps. If a check still fails after 2 fix attempts, stop and report what you tried and the failing output to whoever gave you the task. Ask that same person or agent your questions: once, with your recommendation. With nobody to ask, record the question in your result and continue.

## Context

Read `.agents/ue-project-context.md` if it exists (the `ue-project-context` skill writes it: engine version, module names, conventions, enabled plugins, Gameplay Ability System (GAS) and networking setup). Do not stop if it is missing.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code.

| Request is about… | Go to |
|---|---|
| Plugin, module, ini setup | [Setup](#setup) |
| Creating actions and mapping contexts | [Input Assets](#input-assets) |
| Binding handlers in C++ | [Binding Actions in C++](#binding-actions-in-c) |
| Which event to bind (`Started` vs `Triggered` vs `Completed`) | [Trigger Events](#trigger-events) |
| Hold, tap, double-tap, pulse, chord | [Built-in Triggers](#built-in-triggers) |
| Dead zones, sensitivity, WASD→2D, invert Y | [Built-in Modifiers](#built-in-modifiers) |
| Adding/removing contexts, priority, split-screen | [Mapping Contexts and Priority](#mapping-contexts-and-priority) |
| Enabling/disabling contexts by gameplay state | [Input Mode Filtering](#input-mode-filtering) |
| Player key rebinding, settings screens, saving | [Runtime Key Rebinding](#runtime-key-rebinding) |
| Input on actors with no PlayerController | [Input Without a PlayerController](#input-without-a-playercontroller) |
| Per-platform mapping context swaps | [Per-Platform Input Data](#per-platform-input-data) |
| Writing a new trigger or modifier | [Custom Triggers](#custom-triggers), [Custom Modifiers](#custom-modifiers) |
| Menus, cursors, CommonUI | [UI Input Mode](#ui-input-mode) |
| Debug overlays | [Debugging](#debugging) |

Full per-class parameter tables live in [references/input-action-reference.md](references/input-action-reference.md).

## Setup

1. Always: the module's `Build.cs` lists `"EnhancedInput"`, plus `"InputCore"` if you touch `FKey`/`EKeys` directly and `"GameplayTags"` if you use input-mode filtering or the user-settings failure-reason containers. Check: the module builds.

```csharp
// Build.cs
PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore", "EnhancedInput" });
```

2. Read `Config/DefaultInput.ini`. Add the two lines below only if they are absent or name another class. Check: both keys name the Enhanced Input classes.
```ini
[/Script/Engine.InputSettings]
DefaultPlayerInputClass=/Script/EnhancedInput.EnhancedPlayerInput
DefaultInputComponentClass=/Script/EnhancedInput.EnhancedInputComponent
```

Enhanced Input project settings live on `UEnhancedInputDeveloperSettings` (Project Settings → Engine → Enhanced Input), written to `DefaultInput.ini` under `[/Script/EnhancedInput.EnhancedInputDeveloperSettings]`. Keys that change C++ behaviour: `bEnableUserSettings`, `UserSettingsClass`, `DefaultPlayerMappableKeyProfileClass`, `InputSettingsSaveSlotName`, `bEnableWorldSubsystem`, `DefaultWorldInputClass`, `bEnableInputModeFiltering`, `DefaultMappingContextInputModeQuery`, `DefaultInputMode`, `bEnableDefaultMappingContexts`, `bSendTriggeredEventsWhenInputIsFlushed`.

## Input Assets

Actions and mapping contexts are data assets, normally created in the editor and assigned to `UPROPERTY` pointers (as in the example below) on the Blueprint subclass or the class defaults. C++ alone does not create them: until they are assigned, the code compiles and no handler fires. If you can script the editor, create and assign them with `ue-editor-scripting`. If not, list in your result each asset to create: name, `ValueType`, keys with their triggers and modifiers, and the property it is assigned to.

`UInputAction : UDataAsset`: one per logical player action. The properties that decide the code (all properties: [reference](references/input-action-reference.md)):

| Property | Default | Meaning |
|---|---|---|
| `ValueType` | `EInputActionValueType::Boolean` | `Boolean`, `Axis1D` (float), `Axis2D` (`FVector2D`), `Axis3D` (`FVector`) |
| `AccumulationBehavior` | `TakeHighestAbsoluteValue` | Or `Cumulative`: all mappings sum, so W + S cancel |
| `bConsumeInput` | `true` | Blocks lower-priority Enhanced Input mappings on the same keys |
| `Triggers` / `Modifiers` | empty | Action-level, applied **after** the per-mapping ones |
| `PlayerMappableKeySettings` | `nullptr` | `UPlayerMappableKeySettings`: makes the action rebindable |

`UInputMappingContext : UDataAsset` (IMC): key-to-action bindings, added and removed as a set. Read its mappings with `GetMappings()`. Each `FEnhancedActionKeyMapping` carries `Action`, `Key`, per-mapping `Triggers` and `Modifiers`, and the rebinding settings ([Runtime Key Rebinding](#runtime-key-rebinding)). Member tables: [reference](references/input-action-reference.md).

## Binding Actions in C++

```cpp
// MyCharacter.h
#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Character.h"
#include "MyCharacter.generated.h"

class UInputAction;
class UInputMappingContext;
struct FInputActionValue;

UCLASS()
class MYGAME_API AMyCharacter : public ACharacter
{
	GENERATED_BODY()

public:
	virtual void BeginPlay() override;
	virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent) override;

protected:
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "Input")
	TObjectPtr<UInputMappingContext> DefaultMappingContext;
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "Input")
	TObjectPtr<UInputAction> MoveAction;
	UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "Input")
	TObjectPtr<UInputAction> JumpAction;

	void Move(const FInputActionValue& Value);
	void StartJump();
	void StopJump();
};
```

```cpp
// MyCharacter.cpp
#include "MyCharacter.h"

#include "EnhancedInputComponent.h"
#include "EnhancedInputSubsystems.h"
#include "InputActionValue.h"
#include "Engine/LocalPlayer.h"
#include "GameFramework/PlayerController.h"

void AMyCharacter::SetupPlayerInputComponent(UInputComponent* PlayerInputComponent)
{
	Super::SetupPlayerInputComponent(PlayerInputComponent);

	UEnhancedInputComponent* EIC = Cast<UEnhancedInputComponent>(PlayerInputComponent);
	if (!EIC)
	{
		return;
	}

	EIC->BindAction(MoveAction, ETriggerEvent::Triggered, this, &AMyCharacter::Move);
	EIC->BindAction(JumpAction, ETriggerEvent::Started,   this, &AMyCharacter::StartJump);
	EIC->BindAction(JumpAction, ETriggerEvent::Completed, this, &AMyCharacter::StopJump);
}

void AMyCharacter::BeginPlay()
{
	Super::BeginPlay();

	APlayerController* PC = Cast<APlayerController>(GetController());
	if (UEnhancedInputLocalPlayerSubsystem* Subsystem =
			ULocalPlayer::GetSubsystemFromController<UEnhancedInputLocalPlayerSubsystem>(PC))
	{
		Subsystem->AddMappingContext(DefaultMappingContext, 0);
	}
}

void AMyCharacter::Move(const FInputActionValue& Value)
{
	const FVector2D Axis = Value.Get<FVector2D>();
	AddMovementInput(GetActorForwardVector(), Axis.Y);
	AddMovementInput(GetActorRightVector(), Axis.X);
}

void AMyCharacter::StartJump() { Jump(); }
void AMyCharacter::StopJump() { StopJumping(); }
```

`Started` plus `Completed` on one action, as for Jump here, is safe while the action has no trigger that can report `Ongoing` (see [Common Mistakes](#common-mistakes)).

### Handler signatures

`UEnhancedInputComponent::BindAction` returns `FEnhancedInputActionEventBinding&` and accepts a member function matching one of three native delegate signatures, or a `UFUNCTION` by name:

| Signature | Handler |
|---|---|
| `FEnhancedInputActionHandlerSignature` | `void Handler()` |
| `FEnhancedInputActionHandlerValueSignature` | `void Handler(const FInputActionValue& Value)` |
| `FEnhancedInputActionHandlerInstanceSignature` | `void Handler(const FInputActionInstance& Instance)` |
| `FEnhancedInputActionHandlerDynamicSignature` | `BindAction(Action, Event, Object, FName("OnFirePressed"))` |

`FInputActionInstance` exposes `GetValue()`, `GetTriggerEvent()`, `GetElapsedTime()`, `GetTriggeredTime()` and more (see the reference).

Lambdas and pollable values:
```cpp
EIC->BindActionValueLambda(InteractAction, ETriggerEvent::Triggered,
	[this](const FInputActionValue& Value) { TryInteract(Value.Get<bool>()); });

EIC->BindActionInstanceLambda(ChargeAction, ETriggerEvent::Ongoing,
	[this](const FInputActionInstance& Instance) { SetChargeProgress(Instance.GetElapsedTime()); });

// No delegate — just reflects the current value, poll it from Tick
FEnhancedInputActionValueBinding& LookBinding = EIC->BindActionValue(LookAction);
const FVector2D LookAxis = LookBinding.GetValue().Get<FVector2D>();
```

Removing bindings:
```cpp
FEnhancedInputActionEventBinding& Binding =
	EIC->BindAction(JumpAction, ETriggerEvent::Started, this, &AMyCharacter::StartJump);
const uint32 BindingHandle = Binding.GetHandle(); // uint32

EIC->RemoveBindingByHandle(BindingHandle);   // one binding, later
EIC->ClearBindingsForObject(this);           // every binding owned by this object; ClearActionBindings() drops all
```

## Trigger Events

`ETriggerEvent` is a bitmask describing the trigger-state transitions seen this tick; the reference lists the transitions per event.

| Event | Bind it for |
|---|---|
| `Triggered` | Every active frame; continuous movement |
| `Started` | First frame of evaluation; press-once actions |
| `Ongoing` | Held but not yet triggered (charge build-up) |
| `Canceled` | Released before the trigger condition was met |
| `Completed` | Release after triggering; stop continuous actions |

`Started` always fires before `Triggered` when both occur on the same tick. `Completed` does **not** fire on a tick where any trigger on the action reports `Ongoing`: see [Common Mistakes](#common-mistakes).

## Built-in Triggers

Per-class properties and defaults: [reference](references/input-action-reference.md).

| Class | Display name | Behavior |
|---|---|---|
| `UInputTriggerDown` | Down | Fires every frame the value is actuated (implicit default when an action has no triggers) |
| `UInputTriggerPressed` | Pressed | Once on first actuation; holding does not repeat |
| `UInputTriggerReleased` | Released | Once when the value drops below `ActuationThreshold` after actuation |
| `UInputTriggerHold` | Hold | After `HoldTimeThreshold` seconds; `bIsOneShot = false` keeps firing |
| `UInputTriggerHoldAndRelease` | Hold And Release | On release, if held at least `HoldTimeThreshold` |
| `UInputTriggerTap` | Tap | Released within `TapReleaseTimeThreshold` |
| `UInputTriggerRepeatedTap` | Repeated Tap | `NumberOfTapsWhichTriggerRepeat` taps, each gap under `RepeatDelay` |
| `UInputTriggerPulse` | Pulse | Every `Interval` seconds while held; `TriggerLimit` caps the count |
| `UInputTriggerChordAction` | Chorded Action | Only while `ChordAction` is triggered; injects a `UInputTriggerChordBlocker` into lower-priority mappings of the same key |

`ETriggerType` decides how triggers combine on one action: `Explicit` (at least one must fire), `Implicit` (all must fire), `Blocker` (blocks everything while it is blocking). `ETriggerEventsSupported` declares which `ETriggerEvent`s a trigger can ever produce.

## Built-in Modifiers

Per-mapping modifiers run first, then the action-level `Modifiers` array; each group runs in array order.

| Class | Display name | Effect |
|---|---|---|
| `UInputModifierDeadZone` | Dead Zone | Zero below `LowerThreshold`, remap to 1 at `UpperThreshold` |
| `UInputModifierScalar` | Scalar | Multiply per axis by `FVector Scalar` |
| `UInputModifierScaleByDeltaTime` | Scale By Delta Time | Multiply by frame DeltaTime |
| `UInputModifierNegate` | Negate | Invert the axes selected by `bX` / `bY` / `bZ` |
| `UInputModifierSwizzleAxis` | Swizzle Input Axis Values | Reorder axes; `Order` defaults to `EInputAxisSwizzle::YXZ` |
| `UInputModifierSmooth` | Smooth | Rolling average over recent samples |
| `UInputModifierSmoothDelta` | Smooth Delta | Smoothed normalized delta |
| `UInputModifierResponseCurveExponential` | Response Curve - Exponential | `sign(x) * pow(abs(x), CurveExponent)` per axis |
| `UInputModifierResponseCurveUser` | Response Curve - User Defined | One `UCurveFloat` per axis |
| `UInputModifierFOVScaling` | FOV Scaling | Scale by camera FOV for constant angular speed across zoom |
| `UInputModifierToWorldSpace` | To World Space | 2D axis → world space |

**WASD → Axis2D** (`AccumulationBehavior = Cumulative` on the action):
- `W`: `Swizzle Input Axis Values (YXZ)` → Y = +1
- `S`: `Swizzle Input Axis Values (YXZ)` + `Negate (bY)` → Y = −1
- `D`: none → X = +1
- `A`: `Negate (bX)` → X = −1

**Gamepad stick**: `Dead Zone (Radial)` on every stick mapping. A stick mapped as two 1D axis keys also needs `Swizzle Input Axis Values (YXZ)` after the dead zone on the Y key, for the same reason as W and S. A single 2D stick key does not.

**Mouse look**: `Scalar`, then `Smooth`, then `FOV Scaling` on the mapping. Keep this order.

**You choose the values.** `LowerThreshold = 0.2` (the class default) and `Scalar(0.4, 0.4, 1.0)` are starting points. Tune per game and device toward: no drift at rest, full range reachable, look speed that feels the same across zoom. A feel that the requester states wins. Report your values and why.

## Mapping Contexts and Priority

```cpp
Subsystem->AddMappingContext(GameplayContext, 0);   // higher integer = higher priority
Subsystem->AddMappingContext(VehicleContext, 1);

FModifyContextOptions Options;
Options.bForceImmediately = true;     // rebuild now instead of at end of frame
Options.bNotifyUserSettings = true;   // register these mappings with UEnhancedInputUserSettings
Subsystem->AddMappingContext(MenuContext, 2, Options);

Subsystem->RemoveMappingContext(VehicleContext);
Subsystem->ClearAllMappings();

int32 FoundPriority = 0;
const bool bActive = Subsystem->HasMappingContext(GameplayContext, FoundPriority);
const FInputActionValue Current = Subsystem->GetPlayerInput()->GetActionValue(MoveAction);
```

Both options above default to `false`. The third option of `FModifyContextOptions`, `bIgnoreAllPressedKeysUntilRelease`, defaults to `true`: see [Common Mistakes](#common-mistakes).

With `bConsumeInput = true` (the default), a higher-priority context that maps the same physical key blocks every lower-priority binding of that key. Use it to keep modes apart: a vehicle context consuming Spacebar stops the character's Jump while driving.

`RegistrationTrackingMode` on the IMC: `Untracked` (the first `RemoveMappingContext` wins) or `CountRegistrations` (removed as many times as added: use it when several systems share one IMC).

Each local player owns a separate `UEnhancedInputLocalPlayerSubsystem`, so split-screen contexts never leak between players. Fetch a specific player's subsystem with `ULocalPlayer::GetSubsystem<UEnhancedInputLocalPlayerSubsystem>(LocalPlayer)`, or from its controller as in the example above. Simulate input without a device with `InjectInputForAction(Action, RawValue, Modifiers, Triggers)` or `InjectInputVectorForAction(Action, Value, Modifiers, Triggers)`.

## Input Mode Filtering

Gate whole mapping contexts on a gameplay-tag state instead of adding and removing them. Requires `bEnableInputModeFiltering` on `UEnhancedInputDeveloperSettings`.

- The subsystem holds the current mode (`GetInputMode()`, `SetInputMode(Tags, Options)`), and each IMC is matched as its `InputModeFilterOptions` says. Calls and options: [reference](references/input-action-reference.md).
- Contexts whose query fails stay registered but stop producing input, so priorities and registration counts are untouched.

```cpp
Subsystem->SetInputMode(FGameplayTagContainer(MyGameplayTags::TAG_InputMode_Menu));
```

## Runtime Key Rebinding

`UEnhancedInputUserSettings` (`UserSettings/EnhancedInputUserSettings.h`) is the sanctioned rebinding path. It is a `USaveGame`, created per subsystem when `bEnableUserSettings` is on, and saved to the slot named by `InputSettingsSaveSlotName`.

```cpp
#include "EnhancedInputSubsystems.h"
#include "UserSettings/EnhancedInputUserSettings.h"

void UMyRebindWidget::RebindKey(FName MappingName, const FKey& NewKey)
{
	UEnhancedInputLocalPlayerSubsystem* Subsystem =
		ULocalPlayer::GetSubsystemFromController<UEnhancedInputLocalPlayerSubsystem>(GetOwningPlayer());
	UEnhancedInputUserSettings* Settings = Subsystem ? Subsystem->GetUserSettings() : nullptr;
	if (!Settings)
	{
		return;
	}

	FMapPlayerKeyArgs Args;
	Args.MappingName = MappingName;
	Args.Slot = EPlayerMappableKeySlot::First;
	Args.NewKey = NewKey;

	FGameplayTagContainer FailureReason;
	Settings->MapPlayerKey(Args, FailureReason);
	if (FailureReason.IsEmpty())
	{
		Settings->SaveSettings();
	}
}
```

Register any IMC the settings UI must list, even one never added to the subsystem, with `RegisterInputMappingContext(IMC)`; adding a context with `bNotifyUserSettings = true` does it for you. Profile identifiers are `FString`, not `FGameplayTag` (old and new names: Deprecated table). The calls that read mappings back, reset them and switch profiles are under "UEnhancedInputUserSettings" in the [reference](references/input-action-reference.md).

An action or mapping is only rebindable if it carries a `UPlayerMappableKeySettings`: either on the `UInputAction` or on the `FEnhancedActionKeyMapping` with `SettingBehavior = OverrideSettings`.

## Input Without a PlayerController

`UEnhancedInputWorldSubsystem` (Experimental in 5.8) lets actors that will never be possessed receive input delegates. Enable it with `bEnableWorldSubsystem` in `UEnhancedInputDeveloperSettings`.

```cpp
#include "EnhancedInputComponent.h"
#include "EnhancedInputSubsystems.h"
#include "Engine/World.h"

void AMyDoor::BeginPlay()
{
	Super::BeginPlay();

	// AddActorInputComponent reads AActor::InputComponent, created only for possessed actors.
	if (!InputComponent)
	{
		InputComponent = NewObject<UEnhancedInputComponent>(this, TEXT("DoorInputComponent"));
		InputComponent->RegisterComponent();
	}

	UEnhancedInputComponent* EIC = CastChecked<UEnhancedInputComponent>(InputComponent);
	EIC->BindAction(OpenAction, ETriggerEvent::Started, this, &AMyDoor::Open);

	if (UEnhancedInputWorldSubsystem* WorldInput =
			GetWorld()->GetSubsystem<UEnhancedInputWorldSubsystem>())
	{
		WorldInput->AddActorInputComponent(this);
		WorldInput->AddMappingContext(DoorContext, 0);
	}
}
```

Pair every `AddActorInputComponent` with `RemoveActorInputComponent` on `EndPlay`. Its `AddMappingContext`, `InjectInputForAction` and the other calls behave as on the local-player subsystem, but it has no user settings and no local player.

## Per-Platform Input Data

`UEnhancedInputPlatformSettings::Get()` holds `UEnhancedInputPlatformData` subclasses. Each one defines `MappingContextRedirects`, which swaps one IMC for another on that platform; `GetContextRedirect(Context)` returns the replacement or the original. Use it to substitute a touch or console context without branching in gameplay code. Calling `Get()` needs `DeveloperSettings` in Build.cs. Members: [reference](references/input-action-reference.md).

## Custom Triggers

Subclass `UInputTrigger` and override `UpdateState_Implementation`, returning `ETriggerState::None`, `Ongoing` or `Triggered`.

```cpp
// MyDoubleClickTrigger.h
#pragma once

#include "EnhancedPlayerInput.h"
#include "Engine/World.h"
#include "InputTriggers.h"
#include "MyDoubleClickTrigger.generated.h"

UCLASS(EditInlineNew, meta = (DisplayName = "Double Click"))
class MYGAME_API UMyDoubleClickTrigger : public UInputTrigger
{
	GENERATED_BODY()

public:
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Trigger Settings")
	float DoubleClickThreshold = 0.3f;

protected:
	virtual ETriggerType GetTriggerType_Implementation() const override { return ETriggerType::Explicit; }

	virtual ETriggerState UpdateState_Implementation(
		const UEnhancedPlayerInput* PlayerInput, FInputActionValue ModifiedValue, float DeltaTime) override
	{
		const bool bActuated = IsActuated(ModifiedValue);
		const float Now = PlayerInput->GetWorld()->GetTimeSeconds();

		ETriggerState Result = ETriggerState::None;
		if (bActuated && !bWasActuated)
		{
			if ((Now - LastPressTime) <= DoubleClickThreshold)
			{
				LastPressTime = 0.f;
				Result = ETriggerState::Triggered;
			}
			else
			{
				LastPressTime = Now;
			}
		}

		bWasActuated = bActuated;
		return Result;
	}

private:
	float LastPressTime = 0.f;
	bool bWasActuated = false;
};
```

For time-based triggers derive from `UInputTriggerTimedBase`, which transitions to `Ongoing` on actuation and gives you `HeldDuration`. If your trigger keeps state across mapping rebuilds, override `ReceiveTriggerReinstanced_Implementation` and call `Super`. The other overrides (blockers, debug text) are under "Custom Trigger Interface" in the [reference](references/input-action-reference.md).

## Custom Modifiers

Subclass `UInputModifier` and override:
```cpp
virtual FInputActionValue ModifyRaw_Implementation(
	const UEnhancedPlayerInput* PlayerInput, FInputActionValue CurrentValue, float DeltaTime) override;
```

The returned value is converted back to the action's `ValueType` before further processing, so you may return any shape internally: `FInputActionValue(CurrentValue.GetValueType(), Vector)` preserves it. Override `GetVisualizationColor_Implementation` to control the debug overlay colour. Worked example: [reference](references/input-action-reference.md).

## UI Input Mode

Without CommonUI, switch modes on the PlayerController with `SetInputMode(FInputModeUIOnly())`, `SetInputMode(FInputModeGameAndUI())` or `SetInputMode(FInputModeGameOnly())`.

CommonUI routes input through `UCommonActivatableWidget` stacks and removes most manual `SetInputMode` calls. Enhanced Input and Common Input are unified: turn on `UCommonInputSettings::bEnableEnhancedInputSupport` (Project Settings → Game → Common Input; requires a restart) and CommonUI's click and back actions become `UInputAction` assets — `UCommonUIInputData::EnhancedInputClickAction` and `EnhancedInputBackAction` — instead of data-table rows. Widget stacks, activatable widgets and input configs belong to `ue-ui-umg-slate`.

## Debugging

`ShowDebug EnhancedInput` prints the applied mapping contexts, each action's value and trigger state, and each trigger's `GetDebugState()`. `ShowDebug WorldSubsystemInput` does the same for `UEnhancedInputWorldSubsystem`; `ShowDebug InputSettings` dumps the developer settings; `LogWorldSubsystemInput` at `VeryVerbose` logs every key the world subsystem processes.

**Verify a binding** (check 4 of [Done when](#done-when)): after you add a mapping context and bind an action, run PIE and enter `ShowDebug EnhancedInput`. Check that the context is listed with the expected priority, then press the key and check that the action value changes and the trigger state reaches `Triggered`. If the context is missing, check where it is added (see Common Mistakes). If the value changes but the handler does not run, check the `ETriggerEvent` in `BindAction`.

## Deprecated — do not use

To check a row on the project's engine, search the named header for `UE_DEPRECATED`. A row newer than that engine does not apply there yet: use what the header declares.

| Do not emit | Use instead | Deprecated in, header |
|---|---|---|
| `UInputTriggerCombo` | No replacement: build the sequence from `UInputTriggerChordAction`, timers, or a state machine | `UE_DEPRECATED(5.8)` in `InputTriggers.h` |
| `FInputComboStepData`, `FInputCancelAction` | No replacement | `UE_DEPRECATED(5.8)` in `InputTriggers.h` |
| `FEnhancedInputKeys::ComboKey` | No replacement | `UE_DEPRECATED(5.8)` in `EnhancedInputModule.h` |
| `UInputMappingContext::Mappings` | `DefaultKeyMappings` / `GetMappings()` | `UE_DEPRECATED(5.7)` in `InputMappingContext.h` |
| `UEnhancedInputPlatformSettings::LoadInputDataClasses()`, `InputDataClasses` | `GetInputData()` / `ForEachInputData()` | `UE_DEPRECATED(5.7)` in `EnhancedInputPlatformSettings.h` |
| `UEnhancedPlayerInput::GetAppliedInputContexts()` | `GetAppliedInputContextData()` | `UE_DEPRECATED(5.6)` in `EnhancedPlayerInput.h` |
| `FMapPlayerKeyArgs::ProfileId` (`FGameplayTag`), `SetKeyProfile(FGameplayTag)`, `GetCurrentKeyProfile()`, `GetCurrentKeyProfileIdentifier()`, `GetAllSavedKeyProfiles()`, `GetKeyProfileWithIdentifier()`, `ResetKeyProfileToDefault(FGameplayTag)`, `GetProfileIdentifer()` | `ProfileIdString` (`FString`), `SetActiveKeyProfile(FString)`, `GetActiveKeyProfile()`, `GetActiveKeyProfileId()`, `GetAllAvailableKeyProfiles()`, `GetKeyProfileWithId()`, `ResetKeyProfileIdToDefault(FString)`, `GetProfileIdString()` | `UE_DEPRECATED(5.6)` in `UserSettings/EnhancedInputUserSettings.h` |
| `UPlayerMappableKeySettings::SupportedKeyProfiles` | `SupportedKeyProfileIds` (`TArray<FString>`) | `UE_DEPRECATED(5.6)` in `PlayerMappableKeySettings.h` |
| `UEnhancedInputDeveloperSettings::bShouldLogAllWorldSubsystemInputs` | `LogWorldSubsystemInput` at `VeryVerbose` | `UE_DEPRECATED(5.6)` in `EnhancedInputDeveloperSettings.h` |
| `UPlayerMappableInputConfig` | `UEnhancedInputUserSettings` | `UE_DEPRECATED(5.3)` in `PlayerMappableInputConfig.h` |
| `UInputComponent::BindAxis`, `BindAction(FName, EInputEvent, Object, Func)`, `BindAxisKey`, `BindVectorAxis`, `BindKey`, `BindTouch`, `BindGesture` | `UEnhancedInputComponent::BindAction(UInputAction*, ETriggerEvent, Object, Func)` | `= delete` on `UEnhancedInputComponent`, `EnhancedInputComponent.h` |

## Common Mistakes

**Adding the mapping context in `SetupPlayerInputComponent`:** that call can run before the controller and local player are resolved. Add contexts in `BeginPlay`, `OnPossess`/`PossessedBy`, or a `PlayerControllerChanged` handler.

**Setting `bIgnoreAllPressedKeysUntilRelease = true` "to be safe":** it is already the default on `FModifyContextOptions`, and it is what suppresses ghost inputs from keys held across a context switch. Set it to `false` only when you want a held key to carry into the new context.

**Binding `Triggered` for a button press:** `Triggered` fires every active frame. Use `Started` for press-once and `Completed` for release.

**Expecting `Completed` alongside `Ongoing`:** `Completed` is suppressed on any tick where a trigger reports `Ongoing`. With no trigger (the implicit Down) or an instant one, `Started` plus `Completed` on one action is safe. With Hold, Hold And Release, Tap, Repeated Tap or Pulse, split press and release into two actions with their own triggers.

**No dead zone on sticks:** analog sticks rest at non-zero. Add `Dead Zone (Radial)` to every stick mapping.

**Missing swizzle for WASD:** a keyboard key produces a 1D value on X. Without `Swizzle Input Axis Values (YXZ)` on W and S, forward/back never reaches the Y component of an `Axis2D` action.

**Calling `MapKey`/`UnmapKey` for player rebinding:** those mutate the IMC asset and are editor/config helpers. Use `UEnhancedInputUserSettings::MapPlayerKey` instead, and pass `bNotifyUserSettings = true` when adding contexts you want listed in a rebinding UI.

**Replicating trigger events:** input is client-local. Replicate the result — movement input, ability activation — never the `ETriggerEvent`.

**Legacy binding on a `UEnhancedInputComponent`:** `BindAxis` and the `FName` `BindAction` overloads are `= delete` and fail to compile. Migrate them rather than defining `ENHANCED_INPUT_ALLOW_LEGACY_BINDING=1`.

## Related Skills

- `ue-gameplay-framework`: `APlayerController`, possession, `SetupPlayerInputComponent` lifecycle
- `ue-ui-umg-slate`: CommonUI widget stacks, input configs, cursor and focus
- `ue-character-movement`: consuming `FInputActionValue` through `AddMovementInput`
- `ue-gameplay-abilities`: activating abilities from input, input IDs
- `ue-actor-component-architecture`: `UInputComponent` ownership, `EnableInput`, component-owned input
- `ue-cpp-foundations`: `UFUNCTION` handlers bound by name, `TObjectPtr` properties
- `ue-game-features`: mapping contexts added when a Game Feature plugin activates
- `ue-gameplay-cameras`: look input and FOV scaling that drive the camera
- `ue-mover`: feeding input to a Mover component instead of `AddMovementInput`
