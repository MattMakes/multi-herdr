---
name: ue-gameplay-tags-messaging
description: "Use when defining, querying or replicating Gameplay Tags, or wiring decoupled event messaging between gameplay systems in C++. Also use when the user mentions 'FGameplayTag', 'FGameplayTagContainer', 'FGameplayTagQuery', 'UE_DEFINE_GAMEPLAY_TAG', 'native gameplay tag', 'DefaultGameplayTags.ini', 'GameplayTagList', 'tag redirect', 'MatchesTag', 'HasTagExact', 'RequestGameplayTag', 'UGameplayTagsManager', 'Categories meta', 'tag picker', 'gameplay message', 'message bus', 'event bus' or 'AsyncMessageSystem'. For abilities, effects and cues that consume tags, see ue-gameplay-abilities; for wire cost and RPCs, see ue-networking-replication."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Gameplay Tags and Messaging

Goal: write Unreal Engine C++ that defines, matches, queries and replicates Gameplay Tags and wires decoupled messaging between systems, using only APIs that exist in the project's engine and the lightest mechanism that fits.

**Engine version first.** Every signature here was checked against the UE 5.8 headers. Find the project's engine version (`EngineAssociation` in the `.uproject`). If it is not 5.8, treat each signature as a hint and confirm it in that engine's header before use. These principles hold in any version: every tag has a registered source; compare with native tag variables, not strings; choose parent-aware or exact matching on purpose; build a query once and reuse it; add a redirect with every rename; pick the lightest messaging mechanism.

Gameplay Tags are a built-in runtime module, not a plugin: add `"GameplayTags"` to your `Build.cs` dependencies (public or private: see [Common Mistakes](#common-mistakes)) and include `GameplayTagContainer.h` / `NativeGameplayTags.h` / `GameplayTagsManager.h`.

## Context

Read `.agents/ue-project-context.md` if it exists: the note that the `ue-project-context` skill writes (module names, conventions, enabled plugins, GAS/networking setup). Its names and conventions replace the `MyGame` / `MYGAME_API` placeholders in the samples. Do not stop if it is missing.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code. Whoever gave you the task is who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue with the most likely reading.

| Request is about… | Go to |
|---|---|
| Declaring tags in C++, native tag macros, module setup | [Native Tag Definitions](#native-tag-definitions) |
| Declaring tags in `.ini`, data tables, renaming a tag | [Ini and Data Table Tag Sources](#ini-and-data-table-tag-sources) |
| Testing a tag, container membership, parent vs exact | [Matching Semantics](#matching-semantics) |
| Multi-tag conditions, AND/OR/NOT, designer-authored rules | [Tag Queries](#tag-queries) |
| Actors exposing tags, gates and states built from tags | [Tag-Driven Design](#tag-driven-design) |
| Sending tags over the network, tag cost, hot paths | [Replication and Performance](#replication-and-performance) |
| Broadcasting events between systems without hard references | [Decoupled Messaging](#decoupled-messaging) |
| Tag pickers, `Categories` filtering, per-team tag files | [Editor UX and Filtering](#editor-ux-and-filtering) |

## Done When

- The module builds with the project's own build command, or the result says `not built` and why.
- Every tag the code names has a registered source (a native macro, or an ini or data table row), and each native tag variable is defined in exactly one `.cpp`.
- No name from the [Do Not Emit](#do-not-emit) table is in the diff.
- A renamed tag has a redirect in the same change.
- Every listener the code binds has a matching unbind (`RemoveDynamic`, `UnbindListener`, `UnregisterNativeTagDelegate`).

Report to whoever gave you the task: files changed, built or `not built`, each signature that differed from this skill, open questions.

### When blocked

- **A signature here does not compile, or the engine is not 5.8:** read that engine's header for the symbol, follow the header, and note the difference in the result. With no engine headers to read, write the 5.8 form and mark it unverified.
- **`AsyncMessageSystem` is absent or disabled, or the project forbids experimental plugins:** use the subsystem delegate and say so.
- **No way to build:** deliver the code and report `not built`.
- **The same build error survives 2 fixes:** stop, and report the error text and both attempts.

## Tag Sources

A tag must be registered before it can be requested. Four sources feed the one global dictionary held by `UGameplayTagsManager`:

| Source | Where | Use for |
|---|---|---|
| Native | `UE_DEFINE_GAMEPLAY_TAG*` in a module `.cpp` | Tags C++ compares against by name |
| Default ini | `Config/DefaultGameplayTags.ini`, `+GameplayTagList=` | Tags authored by designers |
| Extra ini | `Config/Tags/*.ini` and plugin config dirs | Per-team or per-plugin tag lists |
| Data table | `UDataTable` of `FGameplayTagTableRow` listed in `GameplayTagTableList` | Bulk import from a spreadsheet |

`EGameplayTagSourceType` (`Native`, `DefaultTagList`, `TagList`, `RestrictedTagList`, `DataTable`, `Invalid`) names these in the editor. Tags are hierarchical: registering `MyGame.State.Stunned` implicitly registers `MyGame.State` and `MyGame`.

## Native Tag Definitions

Declare in a public header, define in exactly one `.cpp` of the same module. The macros `static_assert` that they are used from a `.cpp`.

```cpp
// MyGameplayTags.h
#pragma once

#include "NativeGameplayTags.h"

MYGAME_API UE_DECLARE_GAMEPLAY_TAG_EXTERN(TAG_MyGame_State_Stunned);
MYGAME_API UE_DECLARE_GAMEPLAY_TAG_EXTERN(TAG_MyGame_Damage_Fire);
MYGAME_API UE_DECLARE_GAMEPLAY_TAG_EXTERN(TAG_MyGame_Message_ScoreChanged);
```

```cpp
// MyGameplayTags.cpp
#include "MyGameplayTags.h"

UE_DEFINE_GAMEPLAY_TAG_COMMENT(TAG_MyGame_State_Stunned, "MyGame.State.Stunned", "Character cannot act");
UE_DEFINE_GAMEPLAY_TAG_COMMENT(TAG_MyGame_Damage_Fire, "MyGame.Damage.Fire", "Fire damage channel");
UE_DEFINE_GAMEPLAY_TAG_COMMENT(TAG_MyGame_Message_ScoreChanged, "MyGame.Message.ScoreChanged", "Score changed broadcast");
```

| Macro | Parameters | Effect |
|---|---|---|
| `UE_DECLARE_GAMEPLAY_TAG_EXTERN` | `(TagName)` | `extern FNativeGameplayTag TagName;` - goes in the header, prefixed with your `_API` macro |
| `UE_DEFINE_GAMEPLAY_TAG` | `(TagName, Tag)` | Defines the variable with an empty dev comment |
| `UE_DEFINE_GAMEPLAY_TAG_COMMENT` | `(TagName, Tag, Comment)` | Same plus a developer comment shown in the editor |
| `UE_DEFINE_GAMEPLAY_TAG_STATIC` | `(TagName, Tag)` | `static` - visible only inside that one `.cpp`, with no matching declaration in a header |

`Tag` and `Comment` are bare string literals: the macro wraps `Comment` in `TEXT()` itself. Writing `TEXT("…")` there does not compile.

`FNativeGameplayTag` registers on static construction and unregisters when the module unloads, so tags from a plugin disappear cleanly with the plugin. It converts implicitly to `FGameplayTag` and also exposes `GetTag()`:

```cpp
const FGameplayTag Stunned = TAG_MyGame_State_Stunned.GetTag();
if (OwnedTags.HasTag(TAG_MyGame_State_Stunned))
{
    return;
}
```

**One definition rule:** one definition per tag variable per binary. Two modules defining the same tag *string* is fine: the manager reference-counts registrations. The failure cases are under [Common Mistakes](#common-mistakes).

To register a tag whose name is only known at runtime, call `UGameplayTagsManager::Get().AddNativeGameplayTag`. After startup that call invalidates fast replication (see [Replication and Performance](#replication-and-performance)), so register from `CallOrRegister_OnAddNativeTagsDelegate`, and run code that *consumes* tags from `CallOrRegister_OnDoneAddingNativeTagsDelegate`:

```cpp
// MyGameModule.cpp - members: FDelegateHandle AddTagsHandle, TagsReadyHandle; FGameplayTag SlotTag;
void FMyGameModule::StartupModule()
{
    AddTagsHandle = UGameplayTagsManager::CallOrRegister_OnAddNativeTagsDelegate(
        FSimpleMulticastDelegate::FDelegate::CreateRaw(this, &FMyGameModule::AddRuntimeTags));
    TagsReadyHandle = UGameplayTagsManager::CallOrRegister_OnDoneAddingNativeTagsDelegate(
        FSimpleMulticastDelegate::FDelegate::CreateRaw(this, &FMyGameModule::OnTagsReady));
}

void FMyGameModule::AddRuntimeTags()  // register here
{
    UGameplayTagsManager::Get().AddNativeGameplayTag(
        FName(TEXT("MyGame.Generated.Slot01")), TEXT("Generated at startup"));
}

void FMyGameModule::OnTagsReady()  // consume here: native registration is finished
{
    SlotTag = UGameplayTagsManager::Get().RequestGameplayTag(FName(TEXT("MyGame.Generated.Slot01")));
}

void FMyGameModule::ShutdownModule()
{
    UGameplayTagsManager::UnregisterNativeTagDelegate(AddTagsHandle);
    UGameplayTagsManager::UnregisterNativeTagDelegate(TagsReadyHandle);
}
```

If registration already finished, `CallOrRegister_OnDoneAddingNativeTagsDelegate` runs the delegate immediately and `CallOrRegister_OnAddNativeTagsDelegate` runs it at the end of the current module load (`GameplayTagsManager.h`), so a late call is safe. But in a module that loads late, `OnTagsReady` then runs before `AddRuntimeTags`: keep the tag that `AddNativeGameplayTag` returns instead of requesting it there.

## Ini and Data Table Tag Sources

Project Settings → Gameplay Tags writes `Config/DefaultGameplayTags.ini`:

```ini
[/Script/GameplayTags.GameplayTagsSettings]
ImportTagsFromConfig=True
+GameplayTagList=(Tag="MyGame.State.Stunned",DevComment="Character cannot act")
+GameplayTagList=(Tag="MyGame.Damage.Fire",DevComment="Fire damage channel")
+GameplayTagTableList=/Game/Data/DT_MyGameTags.DT_MyGameTags
+GameplayTagRedirects=(OldTagName="MyGame.State.Stun",NewTagName="MyGame.State.Stunned")
```

| Key | Type | Meaning |
|---|---|---|
| `ImportTagsFromConfig` | `bool` | Master switch for ini-defined tags; read back through `UGameplayTagsManager::ShouldImportTagsFromINI()` |
| `GameplayTagList` | `TArray<FGameplayTagTableRow>` | `Tag` (`FName`) plus `DevComment` (`FString`) |
| `GameplayTagTableList` | `TArray<FSoftObjectPath>` | Data tables of `FGameplayTagTableRow`, loaded by `LoadGameplayTagTables` |
| `GameplayTagRedirects` | `TArray<FGameplayTagRedirect>` | `OldTagName` → `NewTagName`; inherited from `UGameplayTagsList` |
| `CategoryRemapping` | `TArray<FGameplayTagCategoryRemap>` | Remaps an engine `Categories` filter onto project categories |
| `RestrictedConfigFiles` | `TArray<FRestrictedConfigInfo>` | Top-level tags only a named owner may edit |
| `InvalidTagCharacters` | `FString` | Characters rejected in tag names, beyond newline and friends |

**Renaming a tag requires a redirect** in the same change (see [Common Mistakes](#common-mistakes)). `FGameplayTagRedirect` is `{ OldTagName, NewTagName }`. `FGameplayTagRedirectors` is engine-internal and not exported: do not call it from your module.

Extra ini sources (`Config/Tags/`, `AddTagIniSearchPath`, a Game Feature plugin's config directory), restricted tags, redirect chains and the full ini are in [gameplay-tag-reference.md](references/gameplay-tag-reference.md).

## Matching Semantics

`FGameplayTag` is one `FName`. A container keeps the explicitly added tags plus a transient expanded parent list, so parent-aware checks are array lookups, not string parsing.

| Call | Receiver | Semantics | `{"A.1"}` vs `A` |
|---|---|---|---|
| `MatchesTag(TagToCheck)` | `FGameplayTag` | This tag or any parent equals `TagToCheck` | `A.1.MatchesTag(A)` → true; `A.MatchesTag(A.1)` → false |
| `MatchesTagExact(TagToCheck)` | `FGameplayTag` | Names equal | `A.1.MatchesTagExact(A)` → false |
| `MatchesAny(ContainerToCheck)` | `FGameplayTag` | Parent-expanded match against any tag in the container | `A.1.MatchesAny({A,B})` → true |
| `MatchesAnyExact(ContainerToCheck)` | `FGameplayTag` | Container explicitly holds this tag | `A.1.MatchesAnyExact({A,B})` → false |
| `HasTag(TagToCheck)` | `FGameplayTagContainer` | Explicit or parent list contains it | `{A.1}.HasTag(A)` → true |
| `HasTagExact(TagToCheck)` | `FGameplayTagContainer` | Explicit list only | `{A.1}.HasTagExact(A)` → false |
| `HasAny` / `HasAnyExact` | `FGameplayTagContainer` | At least one; **false for an empty argument** | `{A.1}.HasAny({A,B})` → true |
| `HasAll` / `HasAllExact` | `FGameplayTagContainer` | All; **true for an empty argument** | `{A.1,B.1}.HasAll({A,B})` → true |
| `Filter(OtherContainer)` | `FGameplayTagContainer` | New container of tags matching any tag in `OtherContainer`, parents expanded | `{A.1,C}.Filter({A})` → `{A.1}` |
| `FilterExact(OtherContainer)` | `FGameplayTagContainer` | True intersection, exact names | `{A.1,C}.FilterExact({A})` → `{}` |

The empty-argument asymmetry is deliberate: "any of nothing" is false, "all of nothing" is true. Gates written as `RequiredTags.IsEmpty() || Owned.HasAll(RequiredTags)` are redundant.

```cpp
FGameplayTagContainer MakeStateTags(const FGameplayTagContainer& ExtraTags)
{
    FGameplayTagContainer Owned;
    Owned.AddTag(TAG_MyGame_State_Stunned);    // checks uniqueness and refills parents
    Owned.AddTagFast(TAG_MyGame_Damage_Fire);  // no uniqueness check
    Owned.AppendTags(ExtraTags);
    Owned.RemoveTag(TAG_MyGame_State_Stunned);

    return Owned;
}
```

`Num`, `First`, `Last`, `ToStringSimple` (for log lines) and parent navigation (`RequestDirectParent`, `GetGameplayTagParents`, `ParseParentTags`) are under "FGameplayTag" and "FGameplayTagContainer" in [gameplay-tag-reference.md](references/gameplay-tag-reference.md).

## Tag Queries

`FGameplayTagQuery` is a compiled token stream - cheap to evaluate, expensive to build. Build it once, store it, evaluate it many times.

```cpp
bool ShouldBurn(const FGameplayTagContainer& OwnedTags)
{
    FGameplayTagContainer Elements;
    Elements.AddTag(TAG_MyGame_Damage_Fire);

    // (any element tag) AND NOT Stunned
    FGameplayTagQuery ComplexQuery = FGameplayTagQuery::BuildQuery(
        FGameplayTagQueryExpression()
            .AllExprMatch()
            .AddExpr(FGameplayTagQueryExpression().AnyTagsMatch().AddTags(Elements))
            .AddExpr(FGameplayTagQueryExpression().NoTagsMatch().AddTag(TAG_MyGame_State_Stunned)));

    return ComplexQuery.Matches(OwnedTags);
}
```

The shortcut form covers the common cases without an expression tree:

```cpp
FGameplayTagContainer Blocking;
Blocking.AddTag(TAG_MyGame_State_Stunned);
const FGameplayTagQuery BlockedQuery = FGameplayTagQuery::MakeQuery_MatchAnyTags(Blocking);
```

The other `MakeQuery_*` shortcuts and the expression verbs (`AnyTagsMatch`, `AllExprMatch`, `NoTagsMatch` and the rest) are under "FGameplayTagQuery" in [gameplay-tag-reference.md](references/gameplay-tag-reference.md).

Evaluate from either side - `Query.Matches(Container)` or `Container.MatchesQuery(Query)`. Both call the same evaluator.

Expose a query as a `UPROPERTY` and designers get the query editor with no extra work:

```cpp
UPROPERTY(EditDefaultsOnly, BlueprintReadOnly, Category = "Gating")
FGameplayTagQuery ActivationQuery;
```

`ReplaceTagsFast(Tags)` and `ReplaceTagFast(Tag)` swap the tag dictionary of a cached query without rebuilding the token stream; the new container must be the same size.

## Tag-Driven Design

Anything that owns tags should expose them through `IGameplayTagAssetInterface` so unrelated systems can ask without casting:

```cpp
// MyTaggedActor.h
#pragma once

#include "GameFramework/Actor.h"
#include "GameplayTagAssetInterface.h"
#include "GameplayTagContainer.h"
#include "MyTaggedActor.generated.h"

UCLASS()
class MYGAME_API AMyTaggedActor : public AActor, public IGameplayTagAssetInterface
{
    GENERATED_BODY()

public:
    virtual void GetOwnedGameplayTags(FGameplayTagContainer& TagContainer) const override;

protected:
    UPROPERTY(EditAnywhere, BlueprintReadOnly, Category = "Tags", meta = (Categories = "MyGame.State"))
    FGameplayTagContainer OwnedTags;
};
```

The override body is one line: `TagContainer.AppendTags(OwnedTags);`.

`HasMatchingGameplayTag`, `HasAllMatchingGameplayTags` and `HasAnyMatchingGameplayTags` come from the interface for free - they call your `GetOwnedGameplayTags`. From Blueprint the equivalents are `UBlueprintGameplayTagLibrary::DoesTagAssetInterfaceHaveTag`, `HasAnyMatchingGameplayTags` and `GetOwnedGameplayTags`.

**Counted tags:** an `FGameplayTagContainer` is a set, so two sources granting `Stunned` and one removing it leaves nothing. When several sources can grant the same tag, use `FGameplayTagCountContainer` (`GameplayEffectTypes.h`, in the `GameplayAbilities` plugin). It is what the Ability System Component (ASC) of the Gameplay Ability System (GAS) uses for owned tags. With GAS in the project, do not own a count container: use the ASC's loose tags (tags added to the ASC directly, not by a gameplay effect; see `ue-gameplay-abilities`).

| Call | Does |
|---|---|
| `UpdateTagCount(Tag, +1/-1, EGameplayTagReplicationState::None)` | Adjusts one tag's count; the third argument has no default |
| `UpdateTagCount(Container, Delta)` | Adjusts every tag of a container; two arguments |
| `GetTagCount(Tag)` / `GetExplicitTagCount(Tag)` | Count including child tags (A.B and A.C added make `GetTagCount(A) == 2`) / this tag only |
| `GetExplicitGameplayTags()` | The current set, for `GetOwnedGameplayTags` |
| `RegisterGameplayTagEvent(Tag, EventType)` | `EventType` is `EGameplayTagEventType::NewOrRemoved` or `AnyCountChange`; returns an `FOnGameplayEffectTagCountChanged` (`void(const FGameplayTag, int32 NewCount)`) to bind |

Design rules that hold up:

- **Tags name states and categories, not objects.** `MyGame.State.Stunned` and `MyGame.Damage.Fire` are good; `MyGame.Actor.Goblin03` is a class reference wearing a tag.
- **Depth is the query.** Keep the hierarchy shallow enough that `HasTag(MyGame.Damage)` is a meaningful question.
- **Author the gate, not the branch.** Expose `FGameplayTagContainer` or `FGameplayTagQuery` properties and let data decide, instead of `if (Tag == SpecificTag)` chains.
- **Never store a tag as `FName` or `FString` on a gameplay type.** Store `FGameplayTag`; it validates, redirects and replicates.

## Replication and Performance

An `FGameplayTag` is a single `FName` - copy it freely, pass it by value. Cost lives in registration and in serialization.

| Concern | Rule |
|---|---|
| Lookup | `RequestGameplayTag` walks a map every call. Resolve once into a native tag or a member, never per tick or per hit |
| Container build-up | `AddTag` refills the parent array each call; `AddTagFast` skips the uniqueness check but still fills parents: use it for data you know is unique, never for user input; `FGameplayTagContainer::CreateFromArray` builds parents once for a whole array |
| Wire format | `FGameplayTag::NetSerialize` and `FGameplayTagContainer::NetSerialize` are registered via `TStructOpsTypeTraits` - a replicated tag property already uses them |
| `FastReplication=True` | Replicates tags by net index instead of name. Client and server dictionaries must be identical, so it breaks if a plugin adds tags on only one side |
| `bDynamicReplication=True` | Per-connection index assignment; slightly more expensive than `FastReplication` but tolerates differing dictionaries. Ignored when `FastReplication` is on |

To size `NetIndexFirstBitSegment`, `NumBitsForContainerSize` and `CommonlyReplicatedTags`, see "Replication settings reference" in [gameplay-tag-reference.md](references/gameplay-tag-reference.md).

`UGameplayTagsManager::Get().DoneAddingNativeTags()` ends native registration. Nothing in this skill needs you to call it: check in the engine's `GameplayTagsManager.cpp` whether the engine already does. After it, adding more tags is unsafe with fast replication because the net index table has already been built and hashed (`GetNetworkGameplayTagNodeIndexHash`).

## Decoupled Messaging

Pick the lightest mechanism that fits:

| Need | Use |
|---|---|
| A few known listeners inside one game | A dynamic multicast delegate on a `UGameInstanceSubsystem` or `UWorldSubsystem` |
| Tag-addressed, hierarchical, cross-thread, typed payloads | `AsyncMessageSystem` plugin (Experimental in 5.8) |
| Ability activation and GAS-side events | `SendGameplayEventToActor` / `RegisterGameplayTagEvent`, owned by `ue-gameplay-abilities` |

The delegate form:

```cpp
DECLARE_DYNAMIC_MULTICAST_DELEGATE_TwoParams(FMyScoreChanged, AActor*, Scorer, int32, NewScore);

UPROPERTY(BlueprintAssignable, Category = "Score")
FMyScoreChanged OnScoreChanged;
```

The `AsyncMessageSystem` plugin is experimental and can change between engine versions: ask whoever gave you the task before adding it to a project that does not already enable it, and re-check each signature in the plugin's headers. Setup (enable the plugin in the `.uproject`, add the `"AsyncMessageSystem"` module), the recipe (payload, listener, sender), the 5.8 signatures, binding options and endpoints are in [gameplay-messaging.md](references/gameplay-messaging.md).

**Per-actor endpoint (true in 5.8, verify in `AsyncMessageBindingComponent.h` and its `.cpp` before applying):** the stock `UAsyncMessageBindingComponent` never sets `bWantsInitializeComponent`, so its endpoint stays null. Subclass it and set `bWantsInitializeComponent = true` in the constructor ([gameplay-messaging.md](references/gameplay-messaging.md)).

**Not in the engine:** `UGameplayMessageSubsystem` and its `GameplayMessageRouter` are Lyra sample code, not shipped in `Engine/`, so `#include "GameFramework/GameplayMessageSubsystem.h"` does not resolve. Port the Lyra files into your own module, or use `AsyncMessageSystem`.

## Editor UX and Filtering

`meta = (Categories = "…")` restricts a tag picker to one subtree. The metadata keys are `Categories` and `GameplayTagFilter`:

```cpp
UPROPERTY(EditDefaultsOnly, BlueprintReadOnly, Category = "Damage", meta = (Categories = "MyGame.Damage"))
FGameplayTag DamageType;

UFUNCTION(BlueprintCallable, Category = "Damage")
void ApplyElement(UPARAM(meta = (GameplayTagFilter = "MyGame.Damage")) FGameplayTag Element);
```

Both keys accept a comma-separated list of roots. `CategoryRemapping` in `UGameplayTagsSettings` redirects an engine-side `Categories` filter onto your own subtree. The lookup functions, per-user tag source settings and editor refresh delegates are under "Editor filtering metadata" in [gameplay-tag-reference.md](references/gameplay-tag-reference.md).

## Do Not Emit

Each row is a name that is deprecated, was removed, or never existed. The Source column says which.

| Do not emit | Use in 5.8 | Source |
|---|---|---|
| `UGameplayTagsManager::OnLastChanceToAddNativeTags()` | `CallOrRegister_OnAddNativeTagsDelegate`, or `AddNativeGameplayTag` directly | `UE_DEPRECATED(5.8)` in `GameplayTagsManager.h` |
| `CallOrRegister_OnDoneAddingNativeTags` | `CallOrRegister_OnDoneAddingNativeTagsDelegate` | Name never existed; `GameplayTagsManager.h` |
| `UGameplayTagsManager::GetSingleTagContainer(Tag)` | `FindTagNode(Tag)` or `FGameplayTag::GetSingleTagContainer()` | `UE_DEPRECATED(5.4)` in `GameplayTagsManager.h` |
| `FGameplayTagContainer::AddParentsForTag` | `ParseParentTags` or `UGameplayTagsManager::ExtractParentTags` | `UE_DEPRECATED(5.4)` in `GameplayTagContainer.h` |
| `UGameplayTagsManager::ShouldClearInvalidTags()` | Nothing - invalid tags are never cleared | `UE_DEPRECATED(5.5)` in `GameplayTagsManager.h` |
| `ClearInvalidTags` ini key | Remove it | `UE_DEPRECATED(5.5)` in `GameplayTagsSettings.h` |
| `+GameplayTagRedirects` under `[/Script/Engine.Engine]` | Same key under `[/Script/GameplayTags.GameplayTagsSettings]` | "deprecated location" error, `GameplayTagRedirectors.cpp` |
| `EGameplayTagMatchType::Explicit` / `IncludeParentTags` | The `Exact` suffix on each call (`HasTagExact`, `MatchesTagExact`) | Enum does not exist in 5.8 |
| `Container.HasTag(Tag, MatchTypeA, MatchTypeB)` | `HasTag(Tag)` or `HasTagExact(Tag)` | One-argument forms only, `GameplayTagContainer.h` |
| `Container.MatchesAll(Other)` | `HasAll(Other)` / `HasAllExact(Other)` | No such member; `GameplayTagContainer.h` |
| `Container.Matches(Query)` | `Container.MatchesQuery(Query)` or `Query.Matches(Container)` | `GameplayTagContainer.h` |
| `MakeQuery_MatchAnyTagsExact` | `MakeQuery_ExactMatchAnyTags` | `GameplayTagContainer.h` |
| `DEFINE_GAMEPLAY_TAG` / `DECLARE_GAMEPLAY_TAG_EXTERN` (no `UE_`) | `UE_DEFINE_GAMEPLAY_TAG` / `UE_DECLARE_GAMEPLAY_TAG_EXTERN` | `NativeGameplayTags.h` |
| `IGameplayTagsModule::Get().GetGameplayTagsManager()` | `UGameplayTagsManager::Get()` | Module exposes only the two change delegates, `GameplayTagsModule.h` |
| `UGameplayMessageSubsystem` (Lyra sample, not engine) | A subsystem delegate, or `AsyncMessageSystem` | See **Not in the engine** under Decoupled Messaging |

## Common Mistakes

**Requesting a tag before the manager has it:** `RequestGameplayTag(FName("MyGame.X"))` during static init or early module startup ensures and returns an empty tag. Use a native tag variable, or defer the lookup into `CallOrRegister_OnDoneAddingNativeTagsDelegate`.

**Two definitions of the same native tag:** `UE_DEFINE_GAMEPLAY_TAG` in a header, or the same variable defined in two `.cpp` files, is a duplicate-symbol link error. Declare once in the header, define once in a `.cpp`; use `UE_DEFINE_GAMEPLAY_TAG_STATIC` for a file-local tag.

**`MatchesTag` where exactness was meant:** `Owned.HasTag(TAG_MyGame_Damage_Fire)` is true for a container holding `MyGame.Damage.Fire.Napalm`, and `DamageType.MatchesTag(FireTag)` is true for any fire subtype. When you need the leaf and only the leaf, use `HasTagExact` / `MatchesTagExact`.

**Hard-coded tag strings in gameplay code:** `RequestGameplayTag(FName("MyGame.State.Stunned"))` sprinkled through a class survives a rename with no compile error and no redirect. One native tag, referenced everywhere.

**Module dependency:** `Engine.Build.cs` lists `"GameplayTags"` as a *public* dependency, so a module that depends on `Engine` already compiles and links tag code. Add `"GameplayTags"` explicitly anyway: public if tag types appear in your public headers, private otherwise. Then the dependency survives if `Engine` is dropped, and include-what-you-use (IWYU) tools see it. A module that does not depend on `Engine` (rare) needs it.

**Renaming an ini tag without a redirect:** every asset referencing the old name loads an invalid tag and `WarnOnInvalidTags` at most logs it. Add `+GameplayTagRedirects=(OldTagName="Old",NewTagName="New")` in the same commit as the rename.

**Calling `AddNativeGameplayTag` late with `FastReplication=True`:** the net index table is already built, so client and server disagree. Register during module startup, or use `bDynamicReplication` instead.

**Building an `FGameplayTagQuery` per frame:** `BuildQuery` emits a token stream. Build it in the constructor or `BeginPlay`, store it, and call `Matches` in the hot path.

## Related Skills

- `ue-gameplay-abilities` - GAS-side tag usage: ability activation gates, granted tags, `RegisterGameplayTagEvent` and gameplay events
- `ue-state-trees` - State Tree conditions and tasks that evaluate tag containers and queries
- `ue-game-features` - plugin-scoped tag ini sources and the activation lifecycle that registers them
- `ue-ai-navigation` - Smart Object and behaviour tag filtering
- `ue-cpp-foundations` - `UPROPERTY`/`UFUNCTION` specifiers, delegates, subsystems that host messaging
- `ue-networking-replication` - replicating tag properties, push model, RPC cost
- `ue-data-assets-tables` - `UDataTable` assets used as a tag source and for tag-keyed data
