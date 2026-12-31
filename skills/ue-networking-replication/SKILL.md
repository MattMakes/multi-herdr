---
name: ue-networking-replication
description: "Use when writing multiplayer C++: replicating a property, choosing an RPC type, tuning relevancy or dormancy, registering replicated subobjects, or turning on push model or Iris. Also use when the user mentions 'replicate a variable', 'OnRep', 'DOREPLIFETIME', 'GetLifetimeReplicatedProps', 'Server RPC', 'NetMulticast', 'WithValidation', 'COND_OwnerOnly', 'HasAuthority', 'ENetRole', 'FFastArraySerializer', 'MARK_PROPERTY_DIRTY_FROM_NAME', 'net dormancy', 'replication graph', 'dedicated server' or 'listen server'. For GAS prediction and attribute replication, see ue-gameplay-abilities; for movement replication and CMC prediction, see ue-character-movement."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Networking & Replication

Goal: write or change multiplayer C++ so that the authoritative value changes only on the server, each client that should see it does, and no other client does. Done when the [Verify](#verify) checks pass, or your report names each check that was not run.

## Model

- The server owns the state. A client holds a copy and never writes it.
- A client sends intent ("I pressed fire"), never a result ("I hit for 40").
- Lasting state goes in a replicated property; a one-shot event goes in an RPC.
- Send to the fewest machines the fewest bytes that still give the right picture.
- A client callback can run more than once for the same value. A repeat must do no harm.

Terms:

- **Owning connection**: the connection (one client's link to the server) of the player whose controller owns the actor through the `SetOwner` chain. A replay connection records a replay.
- **Relevancy**: whether a connection receives an actor at all. **Dormancy**: the actor stays known to clients but sends no updates.
- **Bunch**: one unit of replicated data on an actor's channel to a connection. The initial bunch carries the full state.
- **Stably named**: the object has the same name on every machine (asset, class, map-placed actor). Net-addressable: it replicates or is stably named.
- Autonomous and simulated proxy: see [Net Roles](#net-roles-net-modes-and-authority). **GAS**: Gameplay Ability System. **CMC**: `UCharacterMovementComponent`. **UHT**: Unreal Header Tool. **PIE**: Play In Editor.

## Engine version

Written for **UE 5.8**: a default, signature or status with no other version mark is a 5.8 fact. Find the project's engine version first (`EngineAssociation` in the `.uproject`). On another version that engine's headers are the truth: before you use a symbol or a default from this skill, find it in the file named beside it and read its `UE_DEPRECATED` marker. The rule behind the [Deprecated table](#deprecated--do-not-use): call the accessor, not the public field, and prefer the newest non-deprecated form the project's engine has.

Modules: `Engine`, `NetCore` (push model, fast arrays, condition groups) and `CoreUObject` (`ELifetimeCondition`, `REPNOTIFY_*`); each section names its header.

## Context

Read `.agents/ue-project-context.md` if it exists (module names, conventions, enabled plugins, GAS/networking setup); the `ue-project-context` skill writes it. When it is missing, read the `.uproject`, the module's `Build.cs`, the `*.Target.cs` files and `Config/DefaultEngine.ini` for the same facts.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

Project-wide switches: push model, Iris and the Replication Graph change the whole project (target file, plugin, ini, console variable). Use what the project has on. Turn one on only when the task asks for it; otherwise write code that is correct with it on or off and name the option in your report. Each pays off: push model with many properties that change rarely; the Replication Graph when relevancy scanning shows in a profile; Iris when the project chose it.

| Request is about… | Go to |
|---|---|
| Authority checks, roles, dedicated vs listen server | [Net Roles, Net Modes and Authority](#net-roles-net-modes-and-authority) |
| Replicating a variable, `OnRep_`, `GetLifetimeReplicatedProps` | [Property Replication](#property-replication) |
| Who receives a property (`COND_*`) | [Lifetime Conditions](#lifetime-conditions) |
| Cutting per-frame comparison cost | [Push Model](#push-model) |
| Replicated arrays / inventories | [Fast Array Serialization](#fast-array-serialization) |
| Server/Client/Multicast calls, validation | [Remote Procedure Calls](#remote-procedure-calls) |
| `SetOwner`, relevancy, culling, dormancy | [Ownership, Relevancy and Dormancy](#ownership-relevancy-and-dormancy) |
| Replicating `UObject`s owned by an actor or component | [Subobject Replication](#subobject-replication) |
| Simulated bodies, physics prediction | [Physics Replication](#physics-replication) |
| Iris, `net.Iris.UseIrisReplication` | [Iris Replication System](#iris-replication-system) |
| 50+ connections, spatial relevancy | [Replication Graph](#replication-graph) |
| `UNetDriver`, `UNetConnection`, disconnect detection | [Net Driver and Connections](#net-driver-and-connections) |
| Proving a replicated property or RPC works | [Verify](#verify) |

Worked end-to-end examples: [replication patterns](references/replication-patterns.md). RPC decision tables, reliability matrices and engine RPC declarations: [RPC decision guide](references/rpc-decision-guide.md).

## Net Roles, Net Modes and Authority

`ENetRole` is declared in `Engine/Classes/Engine/EngineTypes.h`.

```cpp
ROLE_None            // not replicated
ROLE_SimulatedProxy  // remote copy driven by replicated state
ROLE_AutonomousProxy // remote copy of the locally controlled pawn/controller
ROLE_Authority       // owns and may mutate this actor
```

Accessors on `AActor` (`GameFramework/Actor.h`): `GetLocalRole()`, `GetRemoteRole()`, `HasAuthority()`, `GetNetMode()`, `IsNetMode(ENetMode)`.

`ENetMode` (`Engine/Classes/Engine/EngineBaseTypes.h`): `NM_Standalone`, `NM_DedicatedServer`, `NM_ListenServer`, `NM_Client`. Every mode below `NM_Client` is a server.

| Machine | `GetLocalRole()` | `GetRemoteRole()` |
|---|---|---|
| Server | `ROLE_Authority` | `ROLE_AutonomousProxy` or `ROLE_SimulatedProxy` |
| Owning client | `ROLE_AutonomousProxy` | `ROLE_Authority` |
| Other clients | `ROLE_SimulatedProxy` | `ROLE_Authority` |

On a listen server the host is `ROLE_Authority` *and* locally controlled: use `APawn::IsLocallyControlled()` to skip host-only or client-only paths.

## Property Replication

```cpp
// MyReplicatedActor.h, class body. A complete header: replication patterns, Pattern 1.
virtual void GetLifetimeReplicatedProps(TArray<FLifetimeProperty>& OutLifetimeProps) const override;

UPROPERTY(ReplicatedUsing = OnRep_Health)
float Health = 100.f;

UPROPERTY(Replicated)
int32 TeamId = 0;

UFUNCTION()
void OnRep_Health(float PreviousHealth);
```

```cpp
// MyReplicatedActor.cpp
#include "MyReplicatedActor.h"
#include "Net/UnrealNetwork.h"

AMyReplicatedActor::AMyReplicatedActor()
{
    bReplicates = true;                     // or SetReplicates(true) at runtime
    SetReplicateMovement(true);
    SetNetUpdateFrequency(10.f);            // replication considerations per second
    SetMinNetUpdateFrequency(2.f);          // throttled floor when nothing changes
    SetNetCullDistanceSquared(225000000.f); // 150 m squared
    NetPriority = 1.f;                      // still a public field in 5.8
}

void AMyReplicatedActor::GetLifetimeReplicatedProps(TArray<FLifetimeProperty>& OutLifetimeProps) const
{
    Super::GetLifetimeReplicatedProps(OutLifetimeProps); // never omit
    DOREPLIFETIME(AMyReplicatedActor, Health);
    DOREPLIFETIME_CONDITION(AMyReplicatedActor, TeamId, COND_InitialOnly);
}

void AMyReplicatedActor::OnRep_Health(float PreviousHealth)
{
    // Clients only. Can repeat: see Ownership, Relevancy and Dormancy.
}
```

Rules:

- `OnRep_` must be a `UFUNCTION()`. Its optional single parameter is the **previous** value and must match the property type.
- Only the authority may write a replicated property. `OnRep_` does not fire on the machine that made the change.
- `UPROPERTY(NotReplicated)` inside a replicated struct excludes a member.
- `FVector_NetQuantize` and its variants (`Engine/NetSerialization.h`) cut world-position bandwidth: see the Bandwidth Reference in [replication patterns](references/replication-patterns.md).
- `FRepMovement` carries location/rotation/velocity when `SetReplicateMovement(true)`; override `virtual void OnRep_ReplicatedMovement()` to post-process it (Pattern 6). The CMC replicates moves itself: see `ue-character-movement`.
- On the first bunch for a connection, every eligible property is sent at once. Keep initial state small and push spawn-only data behind `COND_InitialOnly`.

Macros (`Net/UnrealNetwork.h`): `DOREPLIFETIME`, `DOREPLIFETIME_CONDITION` and `DOREPLIFETIME_WITH_PARAMS_FAST` cover everyday use. The notify, static-array and active-override forms and `DISABLE_REPLICATED_PROPERTY` are declared in the same header.

`FDoRepLifetimeParams` (`Net/UnrealNetwork.h`) is the struct behind the `_WITH_PARAMS` forms:

```cpp
ELifetimeCondition Condition = COND_None;
ELifetimeRepNotifyCondition RepNotifyCondition = REPNOTIFY_OnChanged; // or REPNOTIFY_Always
bool bIsPushBased = false;
```

## Lifetime Conditions

Full `ELifetimeCondition` enum as of 5.8, `CoreUObject/Public/UObject/CoreNetTypes.h`. Bold rows are the ones in normal use:

| Value | Sends to |
|---|---|
| **`COND_None`** | every connection |
| **`COND_InitialOnly`** | initial bunch only |
| **`COND_OwnerOnly`** | the actor's owning connection |
| **`COND_SkipOwner`** | everyone except the owner |
| **`COND_SimulatedOnly`** | connections where the actor is a simulated proxy |
| `COND_AutonomousOnly` | connections where the actor is an autonomous proxy |
| `COND_SimulatedOrPhysics` | simulated proxies or `bRepPhysics` actors |
| `COND_InitialOrOwner` | initial bunch, or the owner |
| `COND_Custom` | always eligible; toggled at runtime via the active-override macros |
| `COND_ReplayOrOwner` | replay connection or the owner |
| `COND_ReplayOnly` | replay connection only |
| `COND_SimulatedOnlyNoReplay` | simulated proxies, never replay |
| `COND_SimulatedOrPhysicsNoReplay` | simulated or `bRepPhysics`, never replay |
| `COND_SkipReplay` | everything except the replay connection |
| `COND_Dynamic` | condition is overridden at runtime; replicates until you set one |
| `COND_Never` | never replicated |
| `COND_NetGroup` | **subobjects only** - connections in the same net condition group |

`COND_NetGroup` setup (condition group manager, `IncludeInNetConditionGroup`): [replication patterns, Pattern 5](references/replication-patterns.md), Net condition groups.

## Push Model

Push model removes the per-frame memcmp of replicated properties: the property is only compared when you mark it dirty. It works with the **classic** net driver and with Iris - it is not an Iris feature.

```cpp
// In GetLifetimeReplicatedProps. Needs "Net/Core/PushModel/PushModel.h".
FDoRepLifetimeParams Params;
Params.bIsPushBased = true;
Params.Condition = COND_OwnerOnly;
DOREPLIFETIME_WITH_PARAMS_FAST(AMyPushActor, Ammo, Params);

// On the authority, after every write.
Ammo -= Count;
MARK_PROPERTY_DIRTY_FROM_NAME(AMyPushActor, Ammo, this);
```

Complete actor: [replication patterns, Pattern 4](references/replication-patterns.md).

- `MARK_PROPERTY_DIRTY_FROM_NAME(ClassName, PropertyName, Object)` is the preferred marker. Static arrays use `MARK_PROPERTY_DIRTY_FROM_NAME_STATIC_ARRAY_INDEX(ClassName, PropertyName, ArrayIndex, Object)` or `MARK_PROPERTY_DIRTY_FROM_NAME_STATIC_ARRAY(ClassName, PropertyName, Object)`.
- It is a project-wide switch (see [Context](#context)) with 2 parts: `bWithPushModel = true;` in the game/server `*.Target.cs` (in 5.8 it defaults to true only for Editor targets, `TargetRules.cs`) and `Net.IsPushModelEnabled=1` (defaults to false in 5.8, `PushModel.cpp`). Until both are on, properties are compared as usual.
- The macros compile to nothing when `WITH_PUSH_MODEL` is off, so the code is always safe to ship (exception: the no-push `MARK_PROPERTY_DIRTY_FROM_NAME_STATIC_ARRAY` stub takes 4 arguments in the 5.8 `PushModel.h`, so the 3-argument form fails to compile there).
- A struct property mutated by reference needs an accessor that marks it dirty before handing out the reference.
- With push model enabled, forgetting one marker means the property silently stops replicating - this is the main cost of opting in.

## Fast Array Serialization

`FFastArraySerializer` (`Net/Serialization/FastArraySerializer.h`, module `NetCore`) sends only changed items instead of the whole array.

The item struct derives from `FFastArraySerializerItem` and may implement any of `PreReplicatedRemove`, `PostReplicatedAdd` and `PostReplicatedChange`, each taking `const struct FMyItemArray& InArraySerializer`.

The array struct derives from `FFastArraySerializer`, implements `NetDeltaSerialize` via `FastArrayDeltaSerialize<ItemType, ArrayType>(Items, DeltaParms, *this)`, and needs `TStructOpsTypeTraits<...> { WithNetDeltaSerializer = true }`. It may also implement the array-level receive hook:

```cpp
void PostReplicatedReceive(const FFastArraySerializer::FPostReplicatedReceiveParameters& Parameters);
```

`FPostReplicatedReceiveParameters::OldArraySize` is the size before the update, which makes this the right place for "the whole list changed, rebuild the UI" work.

Dirty rules, both mandatory (a missing one shows as "my array does not replicate"):

- `MarkItemDirty(Item)` after adding or mutating an item.
- `MarkArrayDirty()` after **removing** an item (it also invalidates the ID map).

Full inventory implementation: [replication patterns, Pattern 3](references/replication-patterns.md).

## Remote Procedure Calls

`UFUNCTION` network specifiers (`UObject/ObjectMacros.h`): `Server`, `Client`, `NetMulticast`, `Reliable`, `Unreliable`, `WithValidation`, `BlueprintAuthorityOnly`, `BlueprintCosmetic`. `Reliable`/`Unreliable` are only valid together with `Server`, `Client` or `NetMulticast`.

```cpp
// Client calls, server executes. WithValidation generates the _Validate pair.
UFUNCTION(Server, Reliable, WithValidation)
void ServerFireWeapon(FVector_NetQuantize Origin, FVector_NetQuantizeNormal Direction);

// Server calls, the owning client executes.
UFUNCTION(Client, Reliable)
void ClientShowKillConfirm(int32 VictimId);

// Server calls, server and every client with this actor relevant execute.
UFUNCTION(NetMulticast, Unreliable)
void MulticastPlayHitEffect(FVector_NetQuantize ImpactPoint);
```

You write `_Implementation` bodies; with `WithValidation` you also write `_Validate`, and returning `false` disconnects the caller.

| Rule | Detail |
|---|---|
| Ownership | A `Server` RPC only routes if the calling client owns the actor through its `SetOwner` chain up to its `APlayerController`. Unowned actors drop the call; the only trace is a `LogNet` Warning "No owning connection for actor…" from `UNetDriver::ProcessRemoteFunction`. |
| Client RPC target | Needs an actor whose owning connection exists; `APlayerController` is the reliable choice. |
| Reliability | `Reliable` for state changes, `Unreliable` for high-frequency cosmetics. Do not send `Reliable` RPCs every tick: once a channel has more than `RELIABLE_BUFFER` (512 in 5.8, `NetConnection.h`) unacked reliable bunches the connection is closed with `ReliableBufferOverflow`. |
| Late joiners | Multicasts are not replayed. Persistent state belongs in a replicated property. |
| Parameters | Net-addressable types only. A `UObject*` that is neither replicated nor stably named (asset, class, map-placed actor) arrives as `nullptr`; pass an id and resolve remotely. |
| Direction | `Client`/`NetMulticast` called on a client are never sent; they just run locally on that client. Guard call sites with `HasAuthority()`. |

## Ownership, Relevancy and Dormancy

```cpp
Weapon->SetOwner(OwningPlayerController);   // server only; drives RPC routing and COND_OwnerOnly
```

Relevancy fields and hooks on `AActor`:

```cpp
bAlwaysRelevant = true;       // ignore distance culling
bOnlyRelevantToOwner = true;  // owner connection only

virtual bool IsNetRelevantFor(const AActor* RealViewer, const AActor* ViewTarget, const FVector& SrcLocation) const override;
virtual float GetNetPriority(const FVector& ViewPos, const FVector& ViewDir, AActor* Viewer, AActor* ViewTarget, UActorChannel* InChannel, float Time, bool bLowBandwidth) override;
```

`SetNetCullDistanceSquared()` sets the squared radius; `NetPriority` breaks ties when bandwidth saturates; `GetReplayPriority()` does the same for replay recording.

Dormancy (`ENetDormancy` in `EngineTypes.h`: `DORM_Never`, `DORM_Awake`, `DORM_DormantAll`, `DORM_DormantPartial`, `DORM_Initial`):

```cpp
NetDormancy = DORM_Initial;        // constructor: map-placed actors start dormant
SetNetDormancy(DORM_DormantAll);   // runtime
FlushNetDormancy();                // push one update, then return to dormant
```

A waking dormant actor is diffed against the replicator the connection kept when it went dormant, so normally only changes are sent; an actor whose channel closed on relevancy gets a full initial bunch when it re-enters range, which fires its `OnRep_`s again. Write `OnRep_` handlers that tolerate repeats.

## Subobject Replication

`bReplicateUsingRegisteredSubObjectList` defaults to **false** in 5.8 (`GDefaultUseSubObjectReplicationList = false` in `Engine/Private/Components/ActorComponent.cpp`, project-wide CVar `net.SubObjects.DefaultUseSubObjectReplicationList`). Opt in per class, or nothing you register replicates:

```cpp
AMyQuestActor::AMyQuestActor()
{
    bReplicates = true;
    bReplicateUsingRegisteredSubObjectList = true;  // protected field; set in the constructor
}
```

`AActor` registration API (`GameFramework/Actor.h`); `UActorComponent` (`Components/ActorComponent.h`) mirrors all but the `ActorComponent` variants:

```cpp
void AddReplicatedSubObject(UObject* SubObject, ELifetimeCondition NetCondition = COND_None);
void RemoveReplicatedSubObject(UObject* SubObject);
void AddActorComponentReplicatedSubObject(UActorComponent* OwnerComponent, UObject* SubObject, ELifetimeCondition NetCondition = COND_None);
void RemoveActorComponentReplicatedSubObject(UActorComponent* OwnerComponent, UObject* SubObject);
void DestroyReplicatedSubObjectOnRemotePeers(UObject* SubObject);
void TearOffReplicatedSubObjectOnRemotePeers(UObject* SubObject);
bool IsUsingRegisteredSubObjectList() const;
```

`RemoveReplicatedSubObject` only stops future updates - the client keeps its copy. Use `DestroyReplicatedSubObjectOnRemotePeers` to delete it remotely, or `TearOffReplicatedSubObjectOnRemotePeers` to leave an orphaned local copy. The subobject must override `virtual bool IsSupportedForNetworking() const` to return `true` and declare its own `GetLifetimeReplicatedProps`.

When the flag is false, the engine instead calls the still-live virtual `ReplicateSubobjects(UActorChannel*, FOutBunch*, FReplicationFlags*)`: forward to `Super::` and call `Channel->ReplicateSubobject(SubObject, *Bunch, *RepFlags)`. Both paths in full: [replication patterns, Pattern 5](references/replication-patterns.md).

## Physics Replication

`EPhysicsReplicationMode` (`EngineTypes.h`) selects how a simulated body is corrected: `Default`, `PredictiveInterpolation`, `Resimulation`, `None`.

```cpp
SetPhysicsReplicationMode(EPhysicsReplicationMode::PredictiveInterpolation);
EPhysicsReplicationMode Mode = GetPhysicsReplicationMode();
```

`PredictiveInterpolation` and `Resimulation` require Project Settings → Physics → Physics Prediction. Keep every interacting body on the same mode. For rollback-style networked physics use `UNetworkPhysicsComponent` (`Engine/Public/Physics/NetworkPhysicsComponent.h`) and the `FAsyncPhysicsTimestamp` handshake on `APlayerController` (`ClientSetupNetworkPhysicsTimestamp`, `ServerSendLatestAsyncPhysicsTimestamp`); collision and body setup belong to `ue-physics-collision`.

Hand off pawn movement that must predict and roll back to `ue-mover` (Mover modes on the Network Prediction or ChaosMover backend), or to `ue-character-movement` for `UCharacterMovementComponent`. This section covers only simulated bodies that are not driven by a movement component.

## Iris Replication System

Iris is the alternative replication backend (plugin `Iris`). In 5.8 the plugin is flagged Beta while Epic's 5.8 notes call it production-ready for licensees: the project decides, not a single task (see [Context](#context)). Runtime module `IrisCore` under `Source/Runtime/Net/Iris`, engine glue under `Engine/Public/Net/Iris`.

To turn it on, when the task asks for it:

- Enable in a module's Build.cs: `SetupIrisSupport(Target);`
- Enable the `Iris` plugin (`EnabledByDefault: false`) and set the runtime switch `net.Iris.UseIrisReplication=1`; it defaults to 0, the classic replication system (`IrisConfig.cpp`).
- Property declaration, RPCs, conditions and push model are unchanged. Iris changes the backend, not the gameplay-facing API.

Actor hooks when Iris is active (`GameFramework/Actor.h`):

```cpp
virtual void FillReplicationParams(const FFillReplicationParamsContext& Context, FActorReplicationParams& OutParams) override; // public
virtual void OnReplicationStartedForIris(const FOnReplicationStartedParams&) override; // protected
virtual void OnStopReplicationForIris(const FOnStopReplicationParams&) override; // protected
```

`UReplicationBridge` and `UObjectReplicationBridge` (`Iris/ReplicationSystem/`) are internal; gameplay code should not derive from them.

## Replication Graph

For high connection counts, replace per-connection relevancy scanning with the ReplicationGraph plugin (Beta in 5.8). Build.cs module: `ReplicationGraph`. It is a project-wide switch: see [Context](#context).

```ini
; DefaultEngine.ini
[/Script/OnlineSubsystemUtils.IpNetDriver]
ReplicationDriverClassName="/Script/MyGame.MyReplicationGraph"
```

```cpp
// MyReplicationGraph.h, in a UCLASS derived from UReplicationGraph ("ReplicationGraph.h")
virtual void InitGlobalActorClassSettings() override;
virtual void InitGlobalGraphNodes() override;
virtual void InitConnectionGraphNodes(UNetReplicationGraphConnection* ConnectionManager) override;
```

`InitGlobalActorClassSettings` sets how each actor class is routed, `InitGlobalGraphNodes` creates the nodes all connections share, `InitConnectionGraphNodes` those of 1 connection. This skill gives the entry points only: before you build a graph, read an example `UReplicationGraph` subclass in the plugin source of the project's engine and check these roles against it.

Node classes (`ReplicationGraph.h`): `UReplicationGraphNode_GridSpatialization2D` (world grid), `UReplicationGraphNode_AlwaysRelevant` (game state, managers), `UReplicationGraphNode_AlwaysRelevant_ForConnection` (controller, player state), `UReplicationGraphNode_ActorList` (hand-built lists), `UReplicationGraphNode_DormancyNode`, `UReplicationGraphNode_DynamicSpatialFrequency`.

## Net Driver and Connections

`UNetDriver` (`Engine/Classes/Engine/NetDriver.h`) owns the connections and drives replication for a world.

```cpp
if (UNetDriver* Driver = GetWorld()->GetNetDriver())
{
    // Driver->ClientConnections - server side, one per client
    // Driver->ServerConnection  - client side, the single upstream connection
}
```

`UNetConnection` (`Engine/Classes/Engine/NetConnection.h`) is one client's connection. Reach it with `AActor::GetNetConnection()` (overridden by `APlayerController`). Split-screen players get a `UChildConnection` (`Engine/ChildConnection.h`) hanging off the parent.

```cpp
UE::Net::FConnectionHandle Handle = Connection->GetConnectionHandle();
UNetConnection* Found = Driver->GetConnectionByHandle(Handle);
const bool bGone = Connection->IsClosingOrClosed(); // USOCK_Closing or USOCK_Closed
EConnectionState State = Connection->GetConnectionState();
```

Prefer `AGameModeBase::Logout` for disconnect handling over polling connection state.

`APlayerController` exists only on the server and its owning client. Data every client needs goes on `APawn`, `APlayerState` or `AGameStateBase` - see `ue-gameplay-framework`.

## Deprecated — do not use

| Do not emit | Use in 5.8 | `UE_DEPRECATED` since, header |
|---|---|---|
| `NetUpdateFrequency = X;` | `SetNetUpdateFrequency(X)` / `GetNetUpdateFrequency()` | 5.5, `GameFramework/Actor.h` |
| `MinNetUpdateFrequency = X;` | `SetMinNetUpdateFrequency(X)` / `GetMinNetUpdateFrequency()` | 5.5, `GameFramework/Actor.h` |
| `NetCullDistanceSquared = X;` | `SetNetCullDistanceSquared(X)` / `GetNetCullDistanceSquared()` | 5.5, `GameFramework/Actor.h` |
| `virtual void BeginReplication()` | `OnReplicationStartedForIris` or `FillReplicationParams` | 5.7, `GameFramework/Actor.h` |
| `virtual void EndReplication(EEndPlayReason::Type)` | `OnStopReplicationForIris` | 5.7, `GameFramework/Actor.h` |
| `BeginReplication(const FActorReplicationParams&)` | override `FillReplicationParams` | 5.7, `GameFramework/Actor.h` |
| `UNetConnection::GetConnectionId()` | `GetConnectionHandle()` | 5.6, `Engine/NetConnection.h` |
| `UNetConnection::SetConnectionId()` | nothing - external code must not set it (`SetConnectionHandle()` is protected) | 5.6, `Engine/NetConnection.h` |
| `UNetConnection::GetParentConnectionId()` | `GetConnectionHandle()` | 5.6, `Engine/NetConnection.h` |
| `UNetDriver::GetConnectionById(uint32)` | `GetConnectionByHandle(FConnectionHandle)` | 5.6, `Engine/NetDriver.h` |
| `UNetDriver::SetPendingDestruction()` | `RequestNetDriverDestruction()` | 5.6, `Engine/NetDriver.h` |
| `FPostReplicatedReceiveParameters::bHasMoreUnmappedReferences` | read `OldArraySize` only | 5.4, `Net/Serialization/FastArraySerializer.h` |
| `UObjectReplicationBridge::DetachInstanceFromRemote` | `DetachRootObjectFromRemote` / `DetachSubObjectFromRemote` | 5.8, `Iris/ReplicationSystem/ObjectReplicationBridge.h` |
| `UNetObjectFactory::FDestroyedContext` | `FDetachContext` | 5.8, `Iris/ReplicationSystem/NetObjectFactory.h` |

## Common Mistakes

A review checklist. Where a line names a section, the reason and the fix are there.

- Registered subobject list assumed on: confirm with `IsUsingRegisteredSubObjectList()`. Subobject Replication.
- `Super::GetLifetimeReplicatedProps` omitted: every inherited replicated property is dropped, including engine state on `AActor` and `APawn`.
- Replicated state mutated on a client: the next server update overwrites it and no rollback happens. Guard with `if (!HasAuthority()) return;` and apply authoritative values in `OnRep_`.
- Push-based property with a write path that does not mark it dirty. Push Model.
- Fast-array removal without `MarkArrayDirty()`. Fast Array Serialization.
- `NetMulticast` used for persistent state. Remote Procedure Calls, Late joiners.
- `Server` RPC on an unowned actor. Remote Procedure Calls, Ownership.
- `OnRep_` that is not a `UFUNCTION()`: UHT rejects `ReplicatedUsing` pointing at a plain member function.
- `Server` RPC that mutates state without `WithValidation`: a client can send any parameter values. Validate in `_Validate`, or better, send an id and look up the authoritative data server-side.
- `OnRep_` that assumes it runs exactly once. Ownership, Relevancy and Dormancy.

## Verify

1. Build the changed target and run its automation tests with `ue-build-verify`. Check: 0 build errors, and the number of tests run, passed and failed is in your report. Add an automation test only when the task asks for one or the changed class already has tests; otherwise write "no test added" in the report.
2. Run Play In Editor (PIE) with Net Mode "Play As Client" and 2 players. Trigger the change on 1 client. Check, by kind of change:
   - Property or RPC: the server and the other client show the new property value or the RPC effect, and an owner-only property or Client RPC reaches only the owning client.
   - Relevancy or dormancy: the actor starts or stops updating on the other client where the change says it should.
   - Subobject: `IsUsingRegisteredSubObjectList()` is true and the client's copy of the subobject is non-null.
   - Push model, Iris or Replication Graph: the checks above pass with the switches the project has on.
3. For a bandwidth change, enter `stat net` in that session, or capture a trace with `-NetTrace=1` (`ue-testing-debugging`, profiling commands). Check: the numbers before and after the change are in your report.

When blocked: fix a failing step and run it again, at most 3 times; then stop and report the step, the exact error and what you tried to whoever gave you the task. If you cannot run the editor, do not report the change as proven: write "not verified in PIE" in the report and list the exact PIE steps for a person to run.

## Related Skills

- Needed by Verify: `ue-build-verify` (build and automation tests), `ue-testing-debugging` (`stat net`, network tracing, automation tests).
- Hand off to: `ue-gameplay-abilities` (GAS prediction, attribute replication), `ue-character-movement` (CMC move replication), `ue-mover` (predicted pawn movement with rollback), `ue-physics-collision`, `ue-gameplay-framework` (which class holds replicated data).
- Also related: `ue-cpp-foundations`, `ue-actor-component-architecture`, `ue-serialization-savegames`, `ue-async-threading`, `ue-gameplay-tags-messaging`, `ue-world-level-streaming`.
