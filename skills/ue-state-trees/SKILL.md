---
name: ue-state-trees
description: "Use when writing or debugging State Tree logic in Unreal Engine C++ - tasks, conditions, evaluators, considerations, schemas, transitions, events or Mass behaviours. Also use when the user mentions 'StateTree', 'state tree', 'FStateTreeTaskBase', 'FStateTreeExecutionContext', 'GetInstanceDataType', 'FInstanceDataType', 'UStateTreeComponent', 'UStateTreeAIComponent', 'FStateTreeReference', 'SendStateTreeEvent', 'EStateTreeRunStatus', 'StateTree schema', 'utility selection', 'scheduled tick', 'FinishTask', or 'Mass StateTree'. For behaviour trees, perception and navigation, see ue-ai-navigation; for Mass processors and fragments, see ue-mass-entity; for USTRUCT basics, see ue-cpp-foundations."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE State Trees

Written against the **UE 5.8** headers. The installed engine's own headers are the authority. Find the project's engine version (`EngineAssociation` in the `.uproject`, or the project context file); when it is not 5.8, or a signature here fails to compile, search the header named next to it for the symbol and use what it declares. The rules that hold across versions are in [Common Mistakes](#common-mistakes).

State Tree is a data-driven hierarchical state machine authored as a `UStateTree` data asset and executed from C++ through an execution context. Runtime types live in the `StateTreeModule` (plugin `StateTree`); actor-facing components and schemas live in `GameplayStateTreeModule` (plugin `GameplayStateTree`). Mass-entity behaviours add `MassAIBehavior` (plugin `MassAI`, Experimental in 5.8) plus `MassEntity`, `MassCore` and `MassSignals`. Add the modules you use to `PublicDependencyModuleNames` in your `.Build.cs`.

## Context

Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, GAS/networking setup). Do not stop if it is missing.

Your job is the C++ side: nodes, schemas, runners and component setup. The state hierarchy, transitions and property bindings are set in the State Tree editor on the binary asset. When the task needs an asset change that you cannot make (`ue-editor-scripting` is the scripted route), write the nodes, then list the editor steps in your result: state name, tasks, transition trigger and target, bindings.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

Terms: **Mass** is the engine's data-oriented framework for many entities. **GAS** is the Gameplay Ability System. A **binding** makes the editor copy a value from one node's property into another's before the node runs. **Context data** is the named objects a schema always supplies (such as `Actor`); **external data** is the typed objects a node asks for in `Link`.

| Request is about… | Go to |
|---|---|
| What the runtime looks like, instance data, contexts | [Architecture](#architecture), [Execution Contexts](#execution-contexts) |
| Writing a task | [Tasks](#tasks) |
| Writing a condition or gating a transition | [Conditions](#conditions) |
| Utility scoring, "pick the best child state" | [Considerations](#considerations) |
| Feeding world data into the tree | [Evaluators](#evaluators), [External Data](#external-data) |
| When and how states change | [Transitions](#transitions), [State Types and Selection](#state-types-and-selection) |
| Tag-driven signals into the tree | [Events](#events) |
| Reacting to a C++ callback instead of polling | [Delegates](#delegates) |
| Restricting which nodes an asset may use | [Schemas](#schemas) |
| Running a tree on an actor or AI controller | [Component and AI Setup](#component-and-ai-setup) |
| Reducing tick cost / sleeping trees | [Scheduled Tick](#scheduled-tick) |
| Thousands of entities | [Mass Entity Integration](#mass-entity-integration) |
| Finishing work from a callback or another thread | [Async Completion](#async-completion) |
| Something is broken: node missing from the picker, crash in `GetInstanceData`, state never entered, Shipping-only build error | [Common Mistakes](#common-mistakes), then [Debugging](references/state-tree-patterns.md#debugging) |
| Proving a finished State Tree change works | [Verify](#verify) |

## Architecture

```
UStateTree (UDataAsset)          IsReadyToRun() must be true before execution
  ├── UStateTreeSchema           which nodes and context data are allowed
  ├── States                     hierarchy of States/Groups/Linked/Subtree
  │     ├── Tasks                work performed while the state is active
  │     ├── EnterConditions      gate on selecting the state
  │     ├── Considerations       utility score used by selection behaviours
  │     └── Transitions          rules for leaving the state
  ├── Evaluators                 global data providers, tick before transitions
  └── Parameters                 FInstancedPropertyBag global parameters
```

Nodes are `USTRUCT`s, not `UObject`s, and every node virtual is `const`. Mutable per-instance state lives in a separate instance-data struct owned by `FStateTreeInstanceData`, which is what persists across frames. The execution context is a short-lived view constructed over that instance data.

| Type | Role |
|---|---|
| `UStateTree` | The compiled asset. `IsReadyToRun()` reports link success |
| `FStateTreeInstanceData` | Persistent runtime storage - hold this, not the context |
| `FStateTreeExecutionContext` | Full read/write context; construct per tick |
| `FStateTreeReference` | `UStateTree*` plus overridden global parameters |
| `EStateTreeRunStatus` | `Running`, `Stopped`, `Succeeded`, `Failed`, `Unset` |

The owner holds `FStateTreeInstanceData` as a `UPROPERTY(Transient)`, builds a context over it each tick, calls `Start(FStartParameters)` once and `Tick(DeltaTime)` on later frames. Full runner: [Running a tree yourself](references/state-tree-patterns.md#running-a-tree-yourself).

`Tick` can be split when transitions must be evaluated after other systems have run: call `TickUpdateTasks(DeltaTime)` first and `TickTriggerTransitions()` afterwards.

## Execution Contexts

5.8 splits the context by capability. Pick the narrowest one that compiles.

| Context | Gets you | Typical use |
|---|---|---|
| `FStateTreeReadOnlyExecutionContext` | `GetOwner`, `GetWorld`, `GetStateTree`, `HasEventToProcess`, `IsValid` | `GetDebugInfo` overrides, gameplay debugger |
| `FStateTreeMinimalExecutionContext` | adds `SendEvent`, `ScheduleNextTick`, scheduled-tick requests | sending an event from outside the tick |
| `FStateTreeExecutionContext` | adds `Start`/`Stop`/`Tick`, instance data, external data, `FinishTask`, `BindDelegate` | everything inside a node |
| `FStateTreeWeakExecutionContext` | weak handles captured for later | lambdas, latent actions, timers |
| `FStateTreeStrongExecutionContext` | resolved access from a weak context | inside the callback, via `MakeStrongExecutionContext()` |

The first 3 rows are one inheritance chain, so a node method taking the full context can call anything above it.

### Async Completion

Capture `FStateTreeWeakExecutionContext` (constructed from the live context) and finish the task when the async work returns. See [state-tree-patterns.md](references/state-tree-patterns.md) for the full latent-task template.

```cpp
const FStateTreeWeakExecutionContext WeakContext = Context.MakeWeakExecutionContext();
OnRequestFinished.AddLambda([WeakContext]()
{
    WeakContext.FinishTask(EStateTreeFinishTaskType::Succeeded);
});
```

Inside a tick, a task finishes itself with `Context.FinishTask(*this, EStateTreeFinishTaskType::Succeeded)` or by returning a completion status from `Tick`.

When the callback runs on a worker thread, follow `ue-async-threading` for the thread-safety rules of the data that the callback touches, and for moving work back to the game thread.

## Schemas

A schema declares which node structs, which classes and which context data an asset may use. `IsStructAllowed` is what makes your nodes appear in the editor, so derive custom nodes from the `*CommonBase` structs the stock schemas accept: `FStateTreeTaskCommonBase`, `FStateTreeConditionCommonBase`, `FStateTreeEvaluatorCommonBase`, `FStateTreeConsiderationCommonBase`, `FStateTreePropertyFunctionCommonBase`.

| Schema | Context data it publishes |
|---|---|
| `UStateTreeComponentSchema` | `Actor` (class from `ContextActorClass`) |
| `UStateTreeAIComponentSchema` | `Actor` (defaults to `APawn`) plus `AIController` |
| `UMassStateTreeSchema` | Mass entity data, via `FMassStateTreeExecutionContext` |

```cpp
// MyGameStateTreeSchema.h
#pragma once
#include "StateTreeSchema.h"
#include "StateTreeExecutionTypes.h"
#include "MyGameStateTreeSchema.generated.h"

UCLASS(BlueprintType, EditInlineNew, CollapseCategories, meta = (DisplayName = "My Game Schema"))
class MYGAME_API UMyGameStateTreeSchema : public UStateTreeSchema
{
    GENERATED_BODY()

protected:
    virtual bool IsStructAllowed(const UScriptStruct* InScriptStruct) const override;
    virtual bool IsClassAllowed(const UClass* InScriptStruct) const override;
    virtual bool IsExternalItemAllowed(const UStruct& InStruct) const override;
    virtual TConstArrayView<FStateTreeExternalDataDesc> GetContextDataDescs() const override;

#if WITH_EDITOR
    virtual bool AllowEvaluators() const override { return true; }
    virtual bool AllowMultipleTasks() const override { return true; }
    virtual bool AllowGlobalParameters() const override { return true; }
    virtual bool AllowUtilityConsiderations() const override { return true; }
#endif

    UPROPERTY()
    TArray<FStateTreeExternalDataDesc> ContextDataDescs;
};
```

`AllowEnterConditions`, `AllowUtilityConsiderations`, `AllowEvaluators`, `AllowMultipleTasks`, `AllowGlobalParameters`, `AllowTasksCompletion` and `AllowQueuedCompilation` are declared inside `#if WITH_EDITOR` in `StateTreeSchema.h` - they only drive the editor/compiler, so your overrides must be guarded the same way or game builds fail with "does not override". `IsStructAllowed`, `IsClassAllowed`, `IsExternalItemAllowed`, `IsScheduledTickAllowed`, `IsStateSelectionAllowed`, `IsStateTypeAllowed` and `GetContextDataDescs` are runtime virtuals in the same header.

## Tasks

Every task overrides the virtuals it needs **and** `GetInstanceDataType()`. The `using FInstanceDataType = …;` alias alone allocates nothing; `FStateTreeNodeBase::GetInstanceDataType()` returns `nullptr` by default (`StateTreeNodeBase.h`) and the compiler reserves no storage, so `Context.GetInstanceData(*this)` then hits `check(Memory != nullptr)` (`PropertyBindingDataView.h`).

| Virtual (verbatim signature) | Returns |
|---|---|
| `EnterState(FStateTreeExecutionContext& Context, const FStateTreeTransitionResult& Transition) const` | `EStateTreeRunStatus` |
| `ExitState(FStateTreeExecutionContext& Context, const FStateTreeTransitionResult& Transition) const` | `void` |
| `StateCompleted(FStateTreeExecutionContext& Context, const EStateTreeRunStatus CompletionStatus, const FStateTreeActiveStates& CompletedActiveStates) const` | `void` |
| `Tick(FStateTreeExecutionContext& Context, const float DeltaTime) const` | `EStateTreeRunStatus` |
| `TriggerTransitions(FStateTreeExecutionContext& Context) const` | `void` |
| `GetDebugInfo(const FStateTreeReadOnlyExecutionContext& Context) const` | `FString` |

```cpp
// MyTimedTask.h
#pragma once
#include "StateTreeTaskBase.h"
#include "StateTreeExecutionContext.h"
#include "MyTimedTask.generated.h"

USTRUCT()
struct FMyTimedTaskInstanceData
{
    GENERATED_BODY()

    UPROPERTY(EditAnywhere, Category = "Parameter")
    float Duration = 2.0f;

    UPROPERTY()
    float ElapsedTime = 0.f;
};

USTRUCT(meta = (DisplayName = "My Timed Task"))
struct FMyTimedTask : public FStateTreeTaskCommonBase
{
    GENERATED_BODY()

    using FInstanceDataType = FMyTimedTaskInstanceData;

    virtual const UStruct* GetInstanceDataType() const override { return FInstanceDataType::StaticStruct(); }

    virtual EStateTreeRunStatus EnterState(FStateTreeExecutionContext& Context,
        const FStateTreeTransitionResult& Transition) const override
    {
        FInstanceDataType& Data = Context.GetInstanceData(*this);
        Data.ElapsedTime = 0.f;
        return EStateTreeRunStatus::Running;
    }

    virtual EStateTreeRunStatus Tick(FStateTreeExecutionContext& Context,
        const float DeltaTime) const override
    {
        FInstanceDataType& Data = Context.GetInstanceData(*this);
        Data.ElapsedTime += DeltaTime;
        return Data.ElapsedTime >= Data.Duration
            ? EStateTreeRunStatus::Succeeded
            : EStateTreeRunStatus::Running;
    }
};
```

Editable parameters usually live on the instance data so they can be bound in the editor; properties placed on the node struct itself are shared by every instance and cannot be bound.

### Behavioural flags

Set these in the task constructor.

| Flag | Default | Effect |
|---|---|---|
| `bShouldStateChangeOnReselect` | `true` | Re-run Exit/Enter when the same state is selected again |
| `bShouldCallTick` | `true` | Call `Tick()`; false also disables property copying |
| `bShouldCallTickOnlyOnEvents` | `false` | Tick only on frames with events (needs `bShouldCallTick` false) |
| `bShouldCopyBoundPropertiesOnTick` | `true` | Refresh bound properties before `Tick()` |
| `bShouldCopyBoundPropertiesOnExitState` | `true` | Refresh bound properties before `ExitState()` |
| `bShouldAffectTransitions` | `false` | Call `TriggerTransitions()` during transition handling |
| `bConsideredForScheduling` | `true` | Include this task when computing the scheduled tick rate |
| `bTaskEnabled` | `true` | Node not disabled in the asset |

`TransitionHandlingPriority` (`EStateTreeTransitionPriority`) orders `TriggerTransitions` across tasks of one state.

## Conditions

`FStateTreeConditionBase::TestCondition(FStateTreeExecutionContext& Context) const` returns `bool` and defaults to `false`. It must be pure: the selection pass may call it several times per frame.

| Member | Purpose |
|---|---|
| `EStateTreeExpressionOperand Operand` | `Copy`, `And`, `Or`, `Multiply` (`Multiply` is considerations only) |
| `int8 DeltaIndent` | Parenthesis level, gives `(A AND B) OR (C AND D)` without nesting |
| `EStateTreeConditionEvaluationMode EvaluationMode` | `Evaluated`, `ForcedTrue`, `ForcedFalse` |

Conditions also receive `EnterState`, `ExitState` and `StateCompleted` (all no-ops by default) so they can cache work across the state's lifetime.

Stock conditions to bind instead of writing your own: [Condition template](references/state-tree-patterns.md#condition-template).

## Considerations

Considerations score a state so a parent can choose between children. The API is marked experimental in the header, so keep custom considerations small.

Template: [Consideration template](references/state-tree-patterns.md#consideration-template). `GetScore` is `protected`; the framework calls the public `GetNormalizedScore`. `Operand` and `DeltaIndent` combine sibling considerations (`And` = min, `Or` = max, `Multiply` = product). Scores only matter for the two utility selection behaviours, and the schema must return true from `AllowUtilityConsiderations()`.

## Evaluators

Evaluators are global (not per-state) and tick before transitions and task ticks. Use them for data many nodes read; use external data for stable references.

```cpp
virtual void TreeStart(FStateTreeExecutionContext& Context) const;
virtual void TreeStop(FStateTreeExecutionContext& Context) const;
virtual void Tick(FStateTreeExecutionContext& Context, const float DeltaTime) const;
virtual FString GetDebugInfo(const FStateTreeReadOnlyExecutionContext& Context) const;
```

`DeltaTime` is `0` when the evaluator is ticked during state pre-selection. Evaluators need `GetInstanceDataType()` like tasks; template: [state-tree-patterns.md](references/state-tree-patterns.md#evaluator-template).

## Transitions

`EStateTreeTransitionTrigger` is a bitmask (`ENUM_CLASS_FLAGS`). Which trigger a state uses is your design decision; [Transition design](references/state-tree-patterns.md#transition-design) matches each situation (reactive, callback, polled, sequential, interrupt) to one.

| Trigger | Value | Fires when |
|---|---|---|
| `OnStateSucceeded` | `0x1` | The state completed with Succeeded |
| `OnStateFailed` | `0x2` | The state completed with Failed |
| `OnStateCompleted` | `0x1｜0x2` | Either of the above |
| `OnTick` | `0x4` | Every tick - always gate with conditions |
| `OnEvent` | `0x8` | A queued event matches the tag |
| `OnDelegate` | `0x10` | A bound delegate was broadcast |

`EStateTreeTransitionPriority`: `Low`, `Normal`, `Medium`, `High`, `Critical`. The first triggered transition of the highest priority wins. Transition types (`EStateTreeTransitionType`): `None`, `Succeeded`, `Failed`, `GotoState`, `Parent`, `NextState`, `NextSelectableState`, `NextParent`, `NextSelectableParent` (`StateTreeTypes.h`). Per-transition flags `bTransitionEnabled` and `bConsumeEventOnSelect` both default to `true`.

From C++, request a transition with `Context.RequestTransition(TargetState, Priority, Fallback)` where `Fallback` is an `EStateTreeSelectionFallback`.

## Delegates

Delegates replace polling when an external system can tell the tree exactly when to react. One node publishes an `FStateTreeDelegateDispatcher` on its instance data, another publishes an `FStateTreeDelegateListener`, and the editor connects the two.

```cpp
// On the listening node's instance data
UPROPERTY(EditAnywhere, Category = "Input")
FStateTreeDelegateListener ArrivedListener;

// EnterState - bind
Context.BindDelegate(Data.ArrivedListener, FSimpleDelegate::CreateLambda([]()
{
    UE_LOG(LogMyGame, Verbose, TEXT("Arrived"));
}));

// ExitState - always unbind
Context.UnbindDelegate(Data.ArrivedListener);

// On the dispatching node
Context.BroadcastDelegate(Data.ArrivedDispatcher);
```

## State Types and Selection

`EStateTreeStateType`: `State`, `Group`, `Linked`, `LinkedAsset`, `Subtree`. `LinkedAsset` states are the sharing mechanism - override them per instance with `FStateTreeReferenceOverrides`.

`EStateTreeStateSelectionBehavior`:

| Behaviour | Effect |
|---|---|
| `None` | State cannot be selected directly |
| `TryEnterState` | Enter this state even if it has children |
| `TrySelectChildrenInOrder` | First child whose enter conditions pass |
| `TrySelectChildrenAtRandom` | Shuffle children, take the first that passes |
| `TrySelectChildrenWithHighestUtility` | Highest consideration score, ties broken in order |
| `TrySelectChildrenAtRandomWeightedByUtility` | Random weighted by normalised score |
| `TryFollowTransitions` | Evaluate the state's transitions instead of entering |

`FStateTreeActiveStates::MaxStates = 8` caps the depth of the active state path. Flatten deeper designs with subtrees or linked assets.

## Events

Events are gameplay-tag messages with an optional payload: `FStateTreeEvent { FGameplayTag Tag; FInstancedStruct Payload; FName Origin; }`.

```cpp
// From outside the tree
StateTreeComp->SendStateTreeEvent(MyTag_AiAlert, FConstStructView::Make(AlertData), TEXT("Perception"));

// From inside a node (available on the minimal context and above)
Context.SendEvent(MyTag_AiAlert, FConstStructView::Make(ResultData), TEXT("MyTask"));
```

`FStateTreeEventQueue::MaxActiveEvents = 64` per instance. Iterate with `Context.ForEachEvent(Lambda)`, whose lambda returns `EStateTreeLoopEvents` (`Next`, `Break`, `Consume`, in `StateTreeEvents.h`) and remove one with `Context.ConsumeEvent(SharedEvent)` (returns `void`). `Context.HasEventToProcess(Tag)` is a cheap existence check. For where gameplay tags are declared, see `ue-gameplay-tags-messaging`.

## External Data

External data gives a node a typed reference to an object or struct supplied by the schema's owner - subsystems, the owning actor, components.

```cpp
TStateTreeExternalDataHandle<UMyWorldSubsystem> SubsystemHandle;
TStateTreeExternalDataHandle<AActor, EStateTreeExternalDataRequirement::Optional> ActorHandle;

virtual bool Link(FStateTreeLinker& Linker) override
{
    Linker.LinkExternalData(SubsystemHandle);
    Linker.LinkExternalData(ActorHandle);
    return true;
}

// Required handles return a reference, Optional handles a pointer
UMyWorldSubsystem& Subsystem = Context.GetExternalData(SubsystemHandle);
AActor* Actor = Context.GetExternalDataPtr(ActorHandle);
```

`Link` returns `bool` (`[[nodiscard]]` on the base, `StateTreeNodeBase.h`); return `true` on success, `false` fails linking.

`UStateTreeComponentSchema::IsExternalItemAllowed` accepts `AActor`, `UActorComponent` and `UWorldSubsystem` subclasses only. The owning actor is published separately as *context data* named `Actor` (and `AIController` for the AI schema); the idiomatic way to reach it is an instance-data property the editor binds automatically:

```cpp
UPROPERTY(EditAnywhere, Category = "Context")
TObjectPtr<AActor> Actor = nullptr;
```

There is no `FStateTreeActorContext` type in the engine - use the above.

## Component and AI Setup

`UStateTreeComponent : UBrainComponent, IGameplayTaskOwnerInterface, IStateTreeSchemaProvider` runs one tree on an actor. `UStateTreeAIComponent` derives from it and returns `UStateTreeAIComponentSchema`, which guarantees an `AAIController` context value - use it on AI controllers.

```cpp
// MyAIController.h - inside the AMyAIController class body
UPROPERTY(VisibleAnywhere, Category = "AI")
TObjectPtr<UStateTreeAIComponent> StateTreeComp;

// MyAIController.cpp
AMyAIController::AMyAIController()
{
    StateTreeComp = CreateDefaultSubobject<UStateTreeAIComponent>(TEXT("StateTree"));
    StateTreeComp->SetStartLogicAutomatically(true);
}
```

`bStartLogicAutomatically` is `protected`; write it through `SetStartLogicAutomatically(const bool)`. Public surface: `SetStateTree`, `SetStateTreeReference`, `AddLinkedStateTreeOverrides(FGameplayTag, FStateTreeReference)`, `RemoveLinkedStateTreeOverrides(FGameplayTag)`, `SendStateTreeEvent`, `GetStateTreeRunStatus`, and the `BlueprintAssignable` `OnStateTreeRunStatusChanged`. `StartLogic`, `StopLogic`, `PauseLogic` and `ResumeLogic` come from `UBrainComponent`.

Subclass and override the protected `SetContextRequirements` / `CollectExternalData` (signatures in `Components/StateTreeComponent.h`) to publish extra context or external data.

To set a tree with overridden global parameters, build an `FStateTreeReference` and pass it to `SetStateTreeReference`. `GetParameters()` returns `const FInstancedPropertyBag&`, so mutating needs `GetMutableParameters()`. Example: [FStateTreeReference and runtime overrides](references/state-tree-patterns.md#fstatetreereference-and-runtime-overrides).

## Scheduled Tick

A tree whose active tasks all opt out of ticking can sleep instead of running every frame. `FStateTreeScheduledTick::MakeSleep()`, `MakeNextFrame()`, `MakeEveryFrames()` and `MakeCustomTickRate(DeltaTime)` describe the desired cadence; `FStateTreeMinimalExecutionContext::AddScheduledTickRequest` / `UpdateScheduledTickRequest` / `RemoveScheduledTickRequest` manage a request, and `ScheduleNextTick()` wakes the tree. `UStateTreeComponent` implements this through `FStateTreeComponentExecutionExtension`, gated by `UStateTreeComponentSchema::IsScheduledTickAllowed()` and the `StateTree.Component.DefaultScheduledTickAllowed` console variable. A task that must not be counted sets `bConsideredForScheduling = false`.

For per-instance descriptions and custom tick scheduling on your own runner, implement `FStateTreeExecutionExtension` (`GetInstanceDescription`, `ScheduleNextTick`, `OnLinkedStateTreeOverridesSet`, `OnBeginApplyTransition`) and pass it in `FStartParameters::ExecutionExtension`.

## Mass Entity Integration

Mass behaviours use `UMassStateTreeSchema` and the `FMassStateTreeTaskBase`, `FMassStateTreeConditionBase` and `FMassStateTreeEvaluatorBase` node types, which add `GetDependencies(UE::MassBehavior::FStateTreeDependencyBuilder&) const` so the dynamically created `UMassStateTreeProcessor` (a `UMassSignalProcessorBase`) can build the right fragment query. Full setup, fragment table, signal names and processor flow are in [state-tree-mass-integration.md](references/state-tree-mass-integration.md). For Mass architecture itself, see `ue-mass-entity`.

## Deprecated - do not use

To check a row on the project's engine, search its header for `UE_DEPRECATED`. On an engine older than the row's version the replacement may not exist: use what the header declares.

| Do not emit | Use in 5.8 | Deprecated in | Header |
|---|---|---|---|
| `Start(const FInstancedPropertyBag*, int32 RandomSeed)` | `Start(FStartParameters)` | 5.8 | `StateTreeExecutionContext.h` |
| `AppendDebugInfoString(FString&, const FStateTreeExecutionContext&)` | `GetDebugInfo(const FStateTreeReadOnlyExecutionContext&)` | 5.8 | `StateTreeEvaluatorBase.h` |
| `EGenericAICheck` operator on the compare conditions | `UE::StateTree::EComparisonOperator` | 5.8 | `Conditions/StateTreeCommonConditions.h` |
| `STATETREE_POD_INSTANCEDATA(Type)` | `UE_STATETREE_ZEROED_TRIVIALLY_COPIED_NO_DESTRUCTOR_INSTANCEDATA(Type)` (or the `_CONSTRUCTED_` variant) | 5.8 | `StateTreeTypes.h` |
| `FStateTreePropertyRefExternalHandle` | `FStateTreePropertyRef` read through the execution context | 5.8 | `StateTreePropertyRef.h` |
| `AddDelegateListener(Listener, Delegate)` | `BindDelegate(Listener, Delegate)` | 5.6 | `StateTreeExecutionContext.h` |
| `RemoveDelegateListener(Listener)` | `UnbindDelegate(Listener)` | 5.6 | `StateTreeExecutionContext.h` |
| `FinishTask(const UE::StateTree::FFinishedTask&, EStateTreeFinishTaskType)` | `FinishTask(const FStateTreeTaskBase&, EStateTreeFinishTaskType)` | 5.6 | `StateTreeExecutionContext.h` |
| `FStateTreeWeakTaskRef` / `FStateTreeStrongTaskRef` | `FStateTreeWeakExecutionContext` | 5.6 | `StateTreeNodeRef.h` |
| `OnBindingChanged(…, const FStateTreePropertyPath&, …)` | the `FPropertyBindingPath` overload | 5.6 | `StateTreeNodeBase.h` |
| `TrySelectChildrenAtUniformRandom` | `TrySelectChildrenAtRandom` | all | `StateTreeTypes.h` |
| `TrySelectChildrenBasedOnRelativeUtility` | `TrySelectChildrenAtRandomWeightedByUtility` | all | `StateTreeTypes.h` |
| `Compile(FStateTreeDataView, TArray<FText>&)` | `Compile(UE::StateTree::ICompileNodeContext&)` | 5.6 (`final` stub) | `StateTreeNodeBase.h` |

## Common Mistakes

**Failed `check(Memory != nullptr)` in `GetInstanceData` - `GetInstanceDataType()` omitted:** `using FInstanceDataType = …;` documents the type; only the override registers storage ([Tasks](#tasks)).

**Storing the execution context:** it is a per-tick view over `FStateTreeInstanceData`. Keep the instance data as a `UPROPERTY(Transient)` on the owner and rebuild the context each tick, or capture `FStateTreeWeakExecutionContext` if you need it later.

**`Timer += DeltaTime;` on a node member does not compile - mutating the node struct:** every node virtual is `const`, so the node cannot change itself. Write to `Context.GetInstanceData(*this)`.

**Node missing from the editor picker - deriving from `FStateTreeTaskBase` directly:** stock schemas only allow `FStateTreeTaskCommonBase` and siblings. Derive from the `*CommonBase` struct (or the Mass/AI base) that your schema accepts.

**Build fails only in Game/Shipping with "does not override" - schema `Allow*` overrides not guarded with `#if WITH_EDITOR`:** the base declares them editor-only ([Schemas](#schemas)), so an unguarded `override` compiles only in the editor.

**An effect runs several times per frame - side effects in `TestCondition`:** selection may test the same condition several times in a frame. Keep it pure; cache in the condition's `EnterState` instead.

**A listener fires for a state that is no longer active - delegates left bound:** `BindDelegate` in `EnterState` requires `UnbindDelegate` in `ExitState`.

**A deep state is never entered - exceeding `MaxStates`:** the active state path is capped at 8. Deeper hierarchies fail selection rather than warning loudly.

**A task never ticks or reads stale bound values - assuming `Tick` runs:** with `bShouldCallTick = false`, or when a scheduled tick puts the tree to sleep, tasks do not tick and bound properties are not copied. Drive those tasks from events or delegates.

## Verify

Goal: prove that the change builds, the asset compiles with it, and the tree runs the states it targets. Done when the 3 checks hold. Report a check you could not run as "not verified" with its reason; step 1 alone is not done.

1. Build the changed target and run its automation tests with `ue-build-verify`. Check: 0 build errors; your result gives the tests run, passed and failed as the run prints them, with 0 failed; each new task, condition or evaluator has at least 1 test that fails without it (`ue-testing-debugging`).
2. Open the State Tree asset in the editor and compile it. Check: the compile reports 0 errors, and every new node shows in the node picker of the asset's schema.
3. Run Play In Editor and watch the instance in the Gameplay Debugger or the Visual Logger, with `GetDebugInfo` overridden on new tasks and evaluators ([Debugging](references/state-tree-patterns.md)). Check: the tree enters, ticks and leaves the states that the change targets.

With no interactive editor: replace step 3 with an automation test that starts the tree and asserts the run status or the active state names (accessors: [Debugging](references/state-tree-patterns.md#debugging)), run in step 1. Step 2 has no substitute here: report it "not verified" and give the editor steps in your result.

When a step fails, fix the cause and rerun it. After 3 failed attempts at one step, stop and report the step, the command, the last output and what you tried to whoever gave you the task.

## Related Skills

- `ue-ai-navigation` - behaviour trees, perception, EQS, navigation and Smart Objects
- `ue-mass-entity` - Mass processors, fragments, traits, entity queries
- `ue-gameplay-abilities` - abilities and effects that drive or react to state changes
- `ue-gameplay-framework` - controllers, pawns and game-mode lifecycle around the tree
- `ue-actor-component-architecture` - component ownership, ticking and replication setup
- `ue-cpp-foundations` - `USTRUCT` rules, delegates, subsystem access
- `ue-gameplay-tags-messaging` - declaring gameplay tags used by State Tree events and transitions
- `ue-async-threading` - thread-safety rules for a task that Async Completion finishes from another thread
- `ue-project-context` - writes `.agents/ue-project-context.md`
- `ue-editor-scripting` - scripted changes to the State Tree asset
- `ue-build-verify` - builds the target and runs the automation tests in Verify
- `ue-testing-debugging` - automation tests, the Gameplay Debugger and the Visual Logger for a State Tree regression
