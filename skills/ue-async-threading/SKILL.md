---
name: ue-async-threading
description: "Use when offloading work off the game thread, dispatching results back to it, running data-parallel loops, or scheduling timers and tickers in UE C++. Also use when the user mentions 'UE::Tasks::Launch', 'FPipe', 'FTaskEvent', 'AsyncTask', 'Async()', 'TFuture', 'TPromise', 'ParallelFor', 'FRunnable', 'FAsyncTask', 'FCriticalSection', 'FRWLock', 'UE::FMutex', 'TMpscQueue', 'IsInGameThread', 'FTSTicker', 'SetTimer', 'thread safety'. For async asset loading, see ue-data-assets-tables; for smart pointers and GC lifetime, see ue-cpp-foundations."
metadata:
  version: "2.0.0"
  engine: "5.8"
---

# UE Async and Threading

Target engine: **UE 5.8**; the signatures below were checked against its headers. Check the project's engine version first (`EngineAssociation` in the `.uproject`). Where a signature here differs from the project's headers, the headers win; the principles in Threading Model, Pattern Selection and Thread Safety Rules still apply. Older forms: [Do Not Write in New Code](#do-not-write-in-new-code).

This skill covers moving work off the game thread and bringing results back: the `UE::Tasks` system (`Tasks/Task.h`, `Tasks/Pipe.h`), `Async`/`TFuture` (`Async/Async.h`, `Async/Future.h`), thread-pool `FAsyncTask` (`Async/AsyncWork.h`), `ParallelFor`, dedicated `FRunnable` threads, locks and lock-free queues, `FTSTicker` and `FTimerManager`. Everything except timers is in the `Core` module; `FTimerManager` is in `Engine`; `ENQUEUE_RENDER_COMMAND` is in `RenderCore`. Build.cs: `PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine" });` and add `"RenderCore"` only when enqueuing render commands.

## Context

Read `.agents/ue-project-context.md` if it exists (engine version, module names, conventions, enabled plugins). Do not stop if it is missing.

Identify the area from the request and the codebase. Ask only when two plausible readings would produce different code: ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue. The work is done when the checks in [Before You Report](#before-you-report) pass.

| Request is about… | Go to |
|---|---|
| Which API fits | [Pattern Selection](#pattern-selection) |
| One-shot background work, chaining, prerequisites, events | [UE::Tasks](#uetasks) |
| Serializing access to a resource without a dedicated thread | [FPipe and FTaskConcurrencyLimiter](#fpipe-and-ftaskconcurrencylimiter) |
| Futures, promises, dispatch to the game thread | [Async, TFuture and AsyncTask](#async-tfuture-and-asynctask) |
| Reusable pooled work unit | [FAsyncTask and FAutoDeleteAsyncTask](#fasynctask-and-fautodeleteasynctask) |
| Data-parallel loops | [ParallelFor](#parallelfor) |
| Long-lived dedicated thread | [FRunnable and FRunnableThread](#frunnable-and-frunnablethread) |
| Locks, events, atomics, queues, shared pointers | [Synchronization](#synchronization) |
| Per-frame callbacks and delayed calls | [Tickers and Timers](#tickers-and-timers) |
| UObject, GC and render-thread rules | [Thread Safety Rules](#thread-safety-rules) |
| What to check before you report done | [Before You Report](#before-you-report) |
| Old forms | [Do Not Write in New Code](#do-not-write-in-new-code) |

## Threading Model

| Thread | Check | Owns |
|---|---|---|
| Game thread | `IsInGameThread()` (`CoreGlobals.h`) | All UObject access, Blueprint, gameplay, timers, tickers |
| Render thread | `IsInRenderingThread()` | Scene proxies, render commands (`ENQUEUE_RENDER_COMMAND`) |
| RHI (Render Hardware Interface) thread | `IsInRHIThread()` | GPU command submission |
| Worker threads | none | `UE::Tasks` scheduler, TaskGraph `AnyThread`, `ParallelFor` |
| Thread pools | none | `GThreadPool`, `GBackgroundPriorityThreadPool`, `GIOThreadPool`; `GLargeThreadPool` only `WITH_EDITOR` (`Misc/QueuedThreadPool.h`) |

Golden rule: UObjects are game-thread-only: the game thread owns them and the garbage collector (GC) collects them. Compute off-thread on plain data, then apply results on the game thread through a `TWeakObjectPtr` (see [Thread Safety Rules](#thread-safety-rules)).

## Pattern Selection

Several rows fit plain background work. Start with `UE::Tasks::Launch` (a starting point: say why when you leave it). Leave it for `Async` when the caller needs a `TFuture` or a choice of execution context, for `FAsyncTask` when the work unit is reused or its owner manages its lifetime, and for `FRunnable` only when the thread lives as long as its owner.

| Need | Use | Result |
|---|---|---|
| One-shot background work, dependencies, chaining | `UE::Tasks::Launch` | `TTask<T>` |
| Run a lambda on the game thread from anywhere | `AsyncTask(ENamedThreads::GameThread, ...)` | none |
| Future-style result with execution-context choice | `Async(EAsyncExecution, ...)` | `TFuture<T>` |
| Serialize tasks touching one resource (FIFO) | `UE::Tasks::FPipe` | `TTask<T>` |
| Cap how many tasks run at once | `UE::Tasks::FTaskConcurrencyLimiter` | none |
| Reusable pooled work unit with owner-managed lifetime | `FAsyncTask<T>` / `FAutoDeleteAsyncTask<T>` | via `GetTask()` |
| Data-parallel loop, caller blocks | `ParallelFor` | none |
| Long-lived thread (socket, file watcher, sim loop) | `FRunnable` + `FRunnableThread::Create` | manual |
| Per-frame callback outside an Actor tick | `FTSTicker::GetCoreTicker().AddTicker` | handle |
| Delayed or repeating call on the game thread | `FTimerManager::SetTimer` | `FTimerHandle` |

## Thread Safety Rules

1. **Game thread only:** any `UPROPERTY` read or write, `UFUNCTION` call, `GetWorld()`, spawning, destroying, component changes, delegates on UObjects, timers, tickers. Guard entry points with `check(IsInGameThread())`. The one exception is the guarded read in rule 3.
2. **Never capture raw `UObject*` or `this` into deferred work.** Capture `TWeakObjectPtr<T>` (`UObject/WeakObjectPtrTemplates.h`) and resolve it with `Get()` on the game thread (on a worker only under rule 3), or build delegates with `CreateWeakLambda`.
3. **GC can run between the launch and the callback.** Default: copy the plain data the work needs on the game thread before you launch. Exception, only when a copy is not possible: a short read-only region on the worker under `FGCScopeGuard` (`UObject/GarbageCollection.h`), which blocks GC for that scope; never hold it around blocking waits ([example](references/thread-safety-guide.md#fgcscopeguard)).
4. **Render thread:** `ENQUEUE_RENDER_COMMAND(MyCommand)([Data](FRHICommandListImmediate& RHICmdList) { UploadOnRenderThread(RHICmdList, Data); });` (`RenderCore/Public/RenderingThread.h`, module `RenderCore`); `FlushRenderingCommands()` from the game thread drains it. Check with `IsInRenderingThread()`.
5. **Shared data needs its own lock** even inside a thread-safe `TSharedPtr`; the refcount is atomic, the payload is not.
6. **Prefer lock-free hand-off:** `TMpscQueue`, `std::atomic`, double-buffering, or one `FPipe` per resource.

Full patterns, lock ordering, double buffering, `FScopedSlowTask` and sanitizer notes: [thread-safety-guide.md](references/thread-safety-guide.md). Async asset loading (`FStreamableManager::RequestAsyncLoad`) belongs to `ue-data-assets-tables`.

## Common Mistakes

**Touching a UObject from a worker:** GC and other game-thread writes race with you.

Avoid:

```cpp
// Health is a UPROPERTY on AMyActor
Async(EAsyncExecution::ThreadPool, [this]() { Health = ComputeHealth(); });
```

Prefer:

```cpp
Async(EAsyncExecution::ThreadPool, [Weak = TWeakObjectPtr<AMyActor>(this)]()
{
    const float NewHealth = ComputeHealth();
    AsyncTask(ENamedThreads::GameThread, [Weak, NewHealth]() { if (AMyActor* A = Weak.Get()) { A->ApplyResult(NewHealth); } });
});
```

**Blocking the game thread right after launching:** `Task.GetResult()` or `Future.Get()` on the next line turns async into sync. Poll `IsCompleted()`/`IsReady()` in Tick, chain with `Prerequisites`, or hop back with `AsyncTask(ENamedThreads::GameThread, Lambda)`.

**Private members in an `FNonAbandonableTask`:** `friend class FAsyncTask<T>` covers the constructor (it runs inside `FAsyncTask`), but not `GetTask().Result` read from your code. Make the result members public.

**Nested `FRWLock` acquisition:** `FRWLock` is not recursive; a read lock inside a read lock (or a write inside a read) deadlocks. Acquire once per call path or switch to `FCriticalSection`.

**Shared mutable state inside `ParallelFor`:** every worker writes the same variable. `Data` is a `TArray<int32>` in both snippets.

Avoid:

```cpp
int32 Total = 0; ParallelFor(Data.Num(), [&](int32 i) { Total += Data[i]; });
```

Prefer:

```cpp
std::atomic<int32> Total{ 0 }; ParallelFor(Data.Num(), [&](int32 i) { Total.fetch_add(Data[i], std::memory_order_relaxed); });
```

**Destroying an `FPipe` or `FRunnable` owner with work in flight:** call `Pipe.WaitUntilEmpty()` and `Thread->Kill(true)` before the destructor body runs.

**Blocking inside `FRunnable::Stop()`:** `Stop()` runs on the caller's thread while `Run()` is still executing; only set an atomic flag or trigger an event, then let `Kill(true)` wait.

**Raw-delegate timers on a dying actor:** `FTimerDelegate::CreateLambda([this]{})` keeps calling after `EndPlay`; use `CreateWeakLambda`/`CreateUObject` and `ClearAllTimersForObject(this)`.

## Before You Report

Goal: threading code that builds against the project's engine and whose every capture and teardown path was checked. Races and shutdown deadlocks do not show by reading.

Done when:

- the changed module builds with no error
- every lambda capture and destructor in the diff passes the six Thread Safety Rules and Common Mistakes
- every thread, pipe, ticker, timer and owner-managed task the diff starts has a stop on its owner's teardown path
- your result says what you ran and what you did not

1. Build with `ue-build-verify` if available, otherwise with the project's own build command. Check: the log ends without an error.
2. Walk rules 1-6 and Common Mistakes over each capture list and destructor in the diff. Check: each capture is plain data, a `TWeakObjectPtr`, or the rule 3 exception, named in your result.
3. Pair each start with its stop: `FRunnableThread::Create` with `Kill(true)` then `delete`, `FPipe` with `WaitUntilEmpty()`, `AddTicker` with `RemoveTicker`, `SetTimer` with `ClearTimer` or `ClearAllTimersForObject`, an owner-managed `FAsyncTask` with `EnsureCompletion()` then `delete`. Check: you can name the line of each stop.
4. Report the build target and result, the pairs of step 3, and each check you did not run (for example ThreadSanitizer) as "not run".

When blocked: if the build fails on a signature taken from this skill, read the project's header, fix the call and build again. After 2 failed builds on the same error (a starting point; a limit given with the task wins), stop and report the error text, the header you read and what you tried to whoever gave you the task.

## UE::Tasks

```cpp
#include "Tasks/Task.h"
// Tasks/Task.h
template<typename TaskBodyType>
UE::Tasks::TTask<TInvokeResult_T<TaskBodyType>> Launch(const TCHAR* DebugName, TaskBodyType&& TaskBody,
    ETaskPriority Priority = ETaskPriority::Normal,
    EExtendedTaskPriority ExtendedPriority = EExtendedTaskPriority::None,
    ETaskFlags Flags = ETaskFlags::None);
// Second overload: the same, with `PrerequisitesCollectionType&& Prerequisites` as the third parameter
```

```cpp
using namespace UE::Tasks;

TArray<int32> Data;
TTask<int32> Sum = Launch(UE_SOURCE_LOCATION, [Data]() { return ComputeSum(Data); });

// Prerequisites: TaskB runs after TaskA completes. Handles are copyable; GetResult() is non-const.
TTask<FVector> TaskA = Launch(UE_SOURCE_LOCATION, []() { return FVector(1.f, 2.f, 3.f); });
TTask<void> TaskB = Launch(UE_SOURCE_LOCATION,
    [TaskA]() mutable { const FVector Pos = TaskA.GetResult(); ConsumePosition(Pos); },
    Prerequisites(TaskA), ETaskPriority::BackgroundNormal);

// Manual gate: nothing after the event starts until Trigger()
FTaskEvent Gate{ UE_SOURCE_LOCATION };
TTask<void> Gated = Launch(UE_SOURCE_LOCATION, []() { DoWork(); }, Prerequisites(Gate));
Gate.Trigger();

// Wait for a group, with timeout (Tasks/Task.h)
TArray<FTask> Group{ TaskB, Gated };
const bool bAllDone = Wait(Group, FTimespan::FromMilliseconds(5.0));

// Cooperative cancellation (Tasks/Task.h: FCancellationToken)
FCancellationToken Token;
Launch(UE_SOURCE_LOCATION, [&Token]() { for (int32 i = 0; i < 1000; ++i) { if (Token.IsCanceled()) { return; } Step(i); } });
Token.Cancel();

// Already-completed task holding a value (useful for uniform interfaces)
TTask<int32> Ready = MakeCompletedTask<int32>(42);
```

**Handle API** (`Tasks/Task.h`): `IsValid()`, `IsCompleted()`, `Wait()`, `Wait(FTimespan Timeout)` returns `bool`, `TryRetractAndExecute()` runs the task inline if not started, `GetResult()` waits then returns `ResultType&` (`check(IsValid())`). Free functions: `Wait(FTask&)`, `Wait(Collection, FTimespan)`, `WaitAny(Collection, Timeout)` returns the index, `Any(Collection)` returns an `FTask` completed when any input completes, `AddNested(Task)` from inside a running task so the parent is not complete until the nested one is.

**Priorities:** `ETaskPriority::Normal` is the default. Passing `EExtendedTaskPriority::GameThreadNormalPri` runs the body on the game thread. All values of `ETaskPriority`, `EExtendedTaskPriority` and `ETaskFlags`, and a full chained example: [threading-patterns.md](references/threading-patterns.md#uetasks-chain-with-ftaskevent-and-cancellation).

A legacy TaskGraph `FGraphEventRef` can be passed directly as the prerequisites argument of `Launch` (`Tasks/TaskPrivate.h`), and collections of them work in `WaitAny`/`Any` (`Tasks/Task.h`), so `UE::Tasks` can wait on TaskGraph work.

## FPipe and FTaskConcurrencyLimiter

`FPipe` executes its tasks one after another (FIFO when no extra prerequisites), so it replaces a dedicated thread guarding a resource. The pipe must outlive its last task; `~FPipe()` asserts `!HasWork()`.

```cpp
#include "Tasks/Pipe.h"
#include "Tasks/TaskConcurrencyLimiter.h"

UE::Tasks::FPipe SavePipe{ TEXT("SavePipe") };                       // explicit FPipe(const TCHAR* InDebugName)
UE::Tasks::TTask<void> First = SavePipe.Launch(UE_SOURCE_LOCATION, []() { WriteChunk(0); });
UE::Tasks::TTask<bool> Second = SavePipe.Launch(UE_SOURCE_LOCATION, []() { return WriteChunk(1); },
    UE::Tasks::ETaskPriority::BackgroundNormal);
const bool bInsidePipe = SavePipe.IsInContext();                     // true only while a pipe task runs on this thread
SavePipe.WaitUntilEmpty();                                           // before destroying the pipe

UE::Tasks::FTaskConcurrencyLimiter Limiter(4 /*MaxConcurrency*/, UE::Tasks::ETaskPriority::BackgroundHigh);
for (int32 Index = 0; Index < 64; ++Index)
{
    Limiter.Push(UE_SOURCE_LOCATION, [Index](uint32 Slot) { ProcessWithScratch(Index, Slot); }); // Slot in [0, MaxConcurrency)
}
Limiter.Wait();                                                      // Wait(FTimespan Timeout = FTimespan::MaxValue())
```

`FPipe::Launch(const TCHAR*, TaskBody, [Prerequisites,] ETaskPriority = Default, EExtendedTaskPriority = None, ETaskFlags = None)` (`Tasks/Pipe.h`). `FTaskConcurrencyLimiter` may be destroyed before its tasks finish; its `Wait` is satisfied once and never re-arms (`Tasks/TaskConcurrencyLimiter.h`).

## Async, TFuture and AsyncTask

```cpp
#include "Async/Async.h"
// Async/Async.h
template<typename CallableType>
auto Async(EAsyncExecution Execution, CallableType&& Callable, TUniqueFunction<void()> CompletionCallback = nullptr) -> TFuture<decltype(Forward<CallableType>(Callable)())>;
// Async/Async.h
CORE_API void AsyncTask(ENamedThreads::Type Thread, TUniqueFunction<void()> Function);
```

`AsyncPool(FQueuedThreadPool&, ...)` (pass `*GThreadPool`) and `AsyncThread(...)` also return a `TFuture`; signatures: [threading-patterns.md](references/threading-patterns.md#async-with-easyncexecution-modes).

| `EAsyncExecution` (`Async/Async.h`) | Runs on |
|---|---|
| `TaskGraph` | Worker thread, short tasks |
| `TaskGraphMainThread` | Game thread, may run inside GC or PostLoad waits - only for code safe anywhere |
| `TaskGraphMainTick` | Game thread inside a Tick - the safe choice for delegates and UObject code |
| `Thread` | New dedicated thread, long-running or blocking I/O |
| `ThreadIfForkSafe` | As `Thread`, fork-aware (read the enum comment in `Async/Async.h` before you use it) |
| `ThreadPool` | `GThreadPool` |
| `LargeThreadPool` | `GLargeThreadPool`, `WITH_EDITOR` only |

```cpp
TFuture<FMyResult> Future = Async(EAsyncExecution::ThreadPool, []() { return ComputeResult(); });
if (Future.IsReady()) { UseResult(Future.Get()); }       // non-blocking check
FMyResult Copy = Future.Get();                            // blocks; does NOT invalidate (Async/Future.h)
Future.Next([](FMyResult Value) { UseResult(Value); });   // continuation receives the value; runs on the completing thread

TPromise<FMyResult> Promise;
TFuture<FMyResult> FromPromise = Promise.GetFuture();   // call once
Async(EAsyncExecution::Thread, [P = MoveTemp(Promise)]() mutable { P.SetValue(ComputeResult()); });

AMyActor* MyActor = FindMyActor();
AsyncTask(ENamedThreads::GameThread, [WeakActor = TWeakObjectPtr<AMyActor>(MyActor), Copy]()
{
    if (AMyActor* Actor = WeakActor.Get()) { Actor->ApplyResult(Copy); }
});
```

**`TFuture<T>`** (`Async/Future.h`): `Get()`, `IsReady()`, `IsValid()`, `Wait()`, `WaitFor(const FTimespan&)`, `WaitUntil(const FDateTime&)`, `Then(Func)` receives `TFuture<T>`, `Next(Func)` receives `T` (both move the state out and invalidate this future), `Consume()` moves the value out and invalidates, `Share()` gives `TSharedFuture<T>`, `Reset()`. **`TPromise<T>`**: `GetFuture()`, `SetValue(const T&)`, `SetValue(T&&)`, `EmplaceValue(Args&&...)`. Continuations run on whichever thread completes the promise - hop to the game thread explicitly.

## FAsyncTask and FAutoDeleteAsyncTask

Reusable work unit on a `FQueuedThreadPool`. Subclass `FNonAbandonableTask` (`Async/AsyncWork.h`), implement `DoWork()` and `GetStatId()`. Result members must be `public` (see [Common Mistakes](#common-mistakes)).

```cpp
#include "Async/AsyncWork.h"

class FMyChunkTask : public FNonAbandonableTask
{
public:
    friend class FAsyncTask<FMyChunkTask>;
    friend class FAutoDeleteAsyncTask<FMyChunkTask>;

    explicit FMyChunkTask(TArray<int32> InInput) : Input(MoveTemp(InInput)) {}

    int32 Result = 0;

    void DoWork()
    {
        for (int32 Value : Input) { Result += Value; }
    }

    FORCEINLINE TStatId GetStatId() const
    {
        RETURN_QUICK_DECLARE_CYCLE_STAT(FMyChunkTask, STATGROUP_ThreadPoolAsyncTasks);
    }

private:
    TArray<int32> Input;
};

// Owner-managed lifetime
TArray<int32> Numbers;
FAsyncTask<FMyChunkTask>* Task = new FAsyncTask<FMyChunkTask>(MoveTemp(Numbers));
Task->StartBackgroundTask();                       // default pool is GThreadPool
const bool bReady = Task->IsDone();                // poll once per frame, never spin
Task->EnsureCompletion();                          // runs the work on this thread if it has not started
const int32 Sum = Task->GetTask().Result;
delete Task;

// Fire-and-forget: deletes itself after DoWork
(new FAutoDeleteAsyncTask<FMyChunkTask>(MoveTemp(Numbers)))->StartBackgroundTask();
```

Pass `GBackgroundPriorityThreadPool` as the pool for low-priority work. Other members (`StartSynchronousTask`, `Cancel`, `WaitCompletionWithTimeout`, `IsWorkDone`), all default arguments and the full template: [threading-patterns.md](references/threading-patterns.md#fnonabandonabletask--fasynctask-template).

## ParallelFor

```cpp
#include "Async/ParallelFor.h"

TArray<UStaticMesh*> Meshes;
ParallelFor(Meshes.Num(), [&Meshes](int32 Index) { ProcessMesh(Meshes[Index]); });   // Body is TFunctionRef<void(int32)>; Flags defaults to None

ParallelFor(TEXT("ProcessMeshes"), Meshes.Num(), 64 /*MinBatchSize*/, [&Meshes](int32 Index) { ProcessMesh(Meshes[Index]); },
    EParallelForFlags::Unbalanced | EParallelForFlags::BackgroundPriority);

struct FMyScratch { TArray<FVector> Buffer; };
TArray<FMyScratch> Contexts;                                          // one per worker task; Body is called as Body(ContextType&, int32 Index)
ParallelForWithTaskContext(TEXT("Normals"), Contexts, Meshes.Num(), 32,
    [&Meshes](FMyScratch& Scratch, int32 Index) { Scratch.Buffer.Reset(); ComputeNormals(Meshes[Index], Scratch.Buffer); });
```

| `EParallelForFlags` (`Async/ParallelFor.h`) | Effect |
|---|---|
| `None` | Default |
| `ForceSingleThread` | Run sequentially on the caller (debugging) |
| `Unbalanced` | Iterations have very different costs; smaller batches |
| `PumpRenderingThread` | Caller pumps render commands while waiting |
| `BackgroundPriority` | Workers run at background priority |

The caller participates and blocks until every iteration finishes. Other variants (`ParallelForTemplate`, `ParallelForWithPreWork`, the context-constructor and existing-context forms) and the oversubscription console variable: [threading-patterns.md](references/threading-patterns.md#parallelfor-variants).

## FRunnable and FRunnableThread

Use only for a dedicated, long-lived thread. Lifecycle on the new thread: `Init()` → `Run()` → `Exit()`. `Stop()` is called from outside by `Kill()`; it must only signal.

```cpp
// HAL/Runnable.h - override verbatim
virtual bool Init();
virtual uint32 Run() = 0;
virtual void Stop();
virtual void Exit();
virtual class FSingleThreadRunnable* GetSingleThreadInterface();   // return a fallback for platforms without multithreading, or nullptr

// HAL/RunnableThread.h
static CORE_API FRunnableThread* Create(class FRunnable* InRunnable, const TCHAR* ThreadName, ...);   // defaults and EThreadPriority values: see the template
virtual bool Kill(bool bShouldWait = true) = 0;    // calls Stop(); with bShouldWait blocks until Run() returns
virtual void WaitForCompletion() = 0;
virtual void Suspend(bool bShouldPause = true) = 0;
virtual void SetThreadPriority(EThreadPriority NewPriority) = 0;
```

Always `Kill(true)` then `delete` the `FRunnableThread*`; killing without waiting leaks and can deadlock (header comment in `HAL/RunnableThread.h`). Sleep with `FPlatformProcess::Sleep(float Seconds)` or block on an `FEventRef` instead of spinning. Full template with shutdown: [threading-patterns.md](references/threading-patterns.md#frunnable-subclass-template).

## Synchronization

| Need | Type | RAII guard | Header |
|---|---|---|---|
| General mutex, recursive | `FCriticalSection` (= `UE::FPlatformRecursiveMutex`) | `FScopeLock Lock(&Mutex)`; `FScopeUnlock` to release inside a scope | `HAL/CriticalSection.h`, `Misc/ScopeLock.h` |
| Many readers, one writer, not recursive | `FRWLock` (= `UE::FPlatformRWLock`) | `FReadScopeLock(FRWLock&)`, `FWriteScopeLock(FRWLock&)`, `FRWScopeLock(Lock, SLT_ReadOnly / SLT_Write)` | `HAL/CriticalSection.h`, `Misc/ScopeRWLock.h` |
| One-byte, non-recursive, unfair, fastest | `UE::FMutex` | `UE::TUniqueLock<UE::FMutex>`; `UE::TDynamicUniqueLock` with `UE::DeferLock` | `Async/Mutex.h`, `Async/UniqueLock.h`, `Async/LockTags.h` |
| Small recursive mutex | `UE::FRecursiveMutex` | `UE::TUniqueLock` | `Async/RecursiveMutex.h` |
| Small readers/writer | `UE::FSharedMutex` (`LockShared/UnlockShared`) | `UE::TSharedLock`, `UE::TUniqueLock` | `Async/SharedMutex.h`, `Async/SharedLock.h` |
| Guard any type with `Lock()/Unlock()` | `UE::TScopeLock<MutexType>` | - | `Misc/ScopeLock.h` |

```cpp
TArray<FVector> Points;
mutable FCriticalSection Mutex;              // mutable so const getters can lock
void Add(const FVector& P) { FScopeLock Lock(&Mutex); Points.Add(P); }

TMap<FName, FVector> Cache;
mutable FRWLock CacheLock;
FVector Read(FName Key) const { FReadScopeLock Lock(CacheLock); return Cache.FindRef(Key); }
void Write(FName Key, FVector V) { FWriteScopeLock Lock(CacheLock); Cache.Add(Key, V); }

int32 Counter = 0;
UE::FMutex SmallMutex;
void Bump() { UE::TUniqueLock Lock(SmallMutex); ++Counter; }
```

**Events:** `FEventRef Event(EEventMode::AutoReset)` (`HAL/Event.h`) is the RAII pooled `FEvent`: `Event->Trigger()`, `Event->Wait()`, `Event->Wait(uint32 WaitTimeMs)`, `Event->Reset()`. Raw pooling: `FEvent* E = FPlatformProcess::GetSynchEventFromPool(bool bIsManualReset = false)` / `FPlatformProcess::ReturnSynchEventToPool(E)` (`GenericPlatformProcess.h`). `UE::FManualResetEvent` (`Async/ManualResetEvent.h`): `Notify()`, `Wait()`, `WaitFor(FMonotonicTimeSpan)`, `Reset()`. Between tasks prefer `UE::Tasks::FTaskEvent` - waiting on it does not block a worker.

**Atomics:** `std::atomic<T>` (`<atomic>`, already included by `Templates/Atomic.h`). For the old atomic wrappers see [Do Not Write in New Code](#do-not-write-in-new-code). Use `std::memory_order_relaxed` for pure flags and counters, `acquire`/`release` when the atomic publishes other data.

**Queues:** `TMpscQueue<T>` (`Containers/MpscQueue.h`) and `TSpscQueue<T>` (`Containers/SpscQueue.h`): `Enqueue(Args&&...)`, `bool Dequeue(T& Out)`, `TOptional<T> Dequeue()`, `T* Peek()`, `IsEmpty()`. Single consumer only.

**Shared pointers:** the default mode is `ESPMode::ThreadSafe`: the refcount is atomic, the pointee is not protected (rule 5 of [Thread Safety Rules](#thread-safety-rules)). The opt-out and an example: [Shared Pointer Modes](references/thread-safety-guide.md#shared-pointer-modes).

## Tickers and Timers

Both run on the game thread. `FTSTicker` is engine-wide and survives level changes; `FTimerManager` is per `UWorld` and pauses with it.

```cpp
#include "Containers/Ticker.h"
// Inside AMyActor, which declares: void Poll(float DeltaTime); void OnFire();
// Containers/Ticker.h - delegate returns true to keep ticking, false to remove itself
FTSTicker::FDelegateHandle TickHandle = FTSTicker::GetCoreTicker().AddTicker(
    FTickerDelegate::CreateWeakLambda(this, [this](float DeltaTime) { Poll(DeltaTime); return true; }), 0.0f /*InDelay*/);
FTSTicker::FDelegateHandle Named = FTSTicker::GetCoreTicker().AddTicker(TEXT("MyPoll"), 0.5f, [](float DeltaTime) { return true; });
FTSTicker::RemoveTicker(TickHandle);            // static; safe with an expired handle
```

`FTickerDelegate` is `DECLARE_DELEGATE_RetVal_OneParam(bool, FTickerDelegate, float)` (`Containers/Ticker.h`). Subclass `FTSTickerObjectBase` and override `virtual bool Tick(float DeltaTime) = 0` for an object that registers itself.

```cpp
#include "TimerManager.h"
// Engine/Public/TimerManager.h
FTimerHandle FireHandle, OnceHandle, DelegateHandle;                  // normally UPROPERTY-free members of AMyActor
FTimerManager& Timers = GetWorldTimerManager();                       // AActor; elsewhere GetWorld()->GetTimerManager()
Timers.SetTimer(FireHandle, this, &AMyActor::OnFire, 1.0f, /*InbLoop*/ true, /*InFirstDelay*/ -1.f);
Timers.SetTimer(OnceHandle, FTimerDelegate::CreateWeakLambda(this, [this]() { OnFire(); }), 2.0f, false);
Timers.SetTimer(DelegateHandle, FTimerDelegate::CreateUObject(this, &AMyActor::OnFire), 1.0f, false, 0.25f);

FTimerHandle NextTick = Timers.SetTimerForNextTick(this, &AMyActor::OnFire);
Timers.PauseTimer(FireHandle); Timers.UnPauseTimer(FireHandle);
const float Remaining = Timers.GetTimerRemaining(FireHandle);          // -1 if not found
Timers.ClearTimer(FireHandle);                                        // invalidates the handle
Timers.ClearAllTimersForObject(this);                                 // clears timers bound to this object; CreateLambda/TFunction timers need ClearTimer(Handle)
```

`FTimerDelegate` is `TDelegate<void(), FNotThreadSafeNotCheckedDelegateUserPolicy>` (`TimerManager.h`); create it with `CreateUObject`, `CreateWeakLambda`, `CreateLambda`, `CreateSP`, `CreateStatic` (`Delegates/DelegateSignatureImpl.inl`). `SetTimer` overloads take a method pointer, `FTimerDelegate`, `FTimerDynamicDelegate`, `TFunction<void(void)>&&`, or no callback (handle-only countdown). Timer examples, `FTimerManagerTimerParameters`, queries and the Blueprint-facing `K2_SetTimer`: [threading-patterns.md](references/threading-patterns.md#ftsticker-and-ftimermanager).

## Do Not Write in New Code

`removed` and `will not compile` fail the build. `deprecated` and `planned for deprecation` compile but are not for new code. `wrong belief` means the quoted reason is false. `preference` is allowed when you extend code that already uses the old form. Statuses are as of UE 5.8; check one in the named header of the project's engine.

| Do not write | Write instead | Status and where to check |
|---|---|---|
| `FTicker::GetCoreTicker()` | `FTSTicker::GetCoreTicker()` | removed: `FTicker` is absent from the 5.8 headers; only `FTSTicker` exists (`Containers/Ticker.h`) |
| `FThreadSafeCounter` | `std::atomic<int32>` | deprecated: header comment "DEPRECATED. Please use `std::atomic<int32>`" (`HAL/ThreadSafeCounter.h`) |
| `FThreadSafeBool` | `std::atomic<bool>` | deprecated: header comment "DEPRECATED" (`HAL/ThreadSafeBool.h`) |
| `TAtomic<T>` | `std::atomic<T>` | planned for deprecation: header comment, no `UE_DEPRECATED` macro yet (`Templates/Atomic.h`) |
| `FExternalMutex` | `TIntrusiveMutex<Params>` (`Async/IntrusiveMutex.h`) | deprecated: `UE_DEPRECATED(5.7)` in `Async/ExternalMutex.h` |
| `TExternalMutex<Params>` | `TIntrusiveMutex<Params>` | deprecated: `UE_DEPRECATED(5.8)` in `Async/ExternalMutex.h` |
| `FPlatformProcess::CreateSynchEvent(...)` | `GetSynchEventFromPool` / `ReturnSynchEventToPool`, or `FEventRef` | deprecated: `UE_DEPRECATED(5.0)` in `GenericPlatform/GenericPlatformProcess.h` |
| `TQueue<T, EQueueMode::Mpsc>` / `EQueueMode::Spsc` | `TMpscQueue<T>` / `TSpscQueue<T>` | planned for deprecation: header comment (`Containers/Queue.h`) |
| `ParallelFor(Num, Body, bool bForceSingleThread, bool bPumpRenderingThread)` | `ParallelFor(Num, Body, EParallelForFlags)` | preference: the bool overload is still in `Async/ParallelFor.h`; the flags form is the documented one |
| `AsyncPool(GThreadPool, ...)` | `AsyncPool(*GThreadPool, ...)` | will not compile: the parameter is `FQueuedThreadPool&` (`Async/Async.h`) |
| `TSharedPtr<T, ESPMode::NotThreadSafe>` "because the default is not thread-safe" | `TSharedPtr<T>` | wrong belief: the default is `ESPMode::ThreadSafe` (`Templates/SharedPointerFwd.h`) |
| `TGraphTask<T>` / `FGraphEventRef` for new work | `UE::Tasks::Launch` / `FTask` | preference: no `UE_DEPRECATED` in `Async/TaskGraphInterfaces.h`. Write it only to extend existing TaskGraph code ([template](references/threading-patterns.md#tgraphtask-template-with-prerequisites)); `FGraphEventRef` is still accepted as a `UE::Tasks` prerequisite (see [UE::Tasks](#uetasks)) |

## Related Skills

- `ue-build-verify` - builds the target and runs the automation tests; step 1 of [Before You Report](#before-you-report), if available
- `ue-cpp-foundations` - `TSharedPtr`/`TWeakObjectPtr`/`TStrongObjectPtr` semantics, GC lifetime, subsystems table
- `ue-data-assets-tables` - `FStreamableManager`, `UAssetManager`, async asset loading and soft references
- `ue-testing-debugging` - Unreal Insights task and thread traces, `stat` commands, logging, automation tests for async code
- `ue-procedural-generation` - long-running generation on `FAsyncTask`/`UE::Tasks`, `ProceduralMeshComponent` hand-off to the game thread
- `ue-mass-entity` - `ParallelForEachEntityChunk`, `EParallelExecutionFlags`, processor threading rules
- `ue-networking-replication` - RPC and replication callbacks always run on the game thread
- `ue-blueprint-cpp-interop` - exposing C++ to Blueprint: UFUNCTION/UPROPERTY meta keys, latent actions and async nodes
- `ue-niagara-effects` - a data interface that background work feeds passes per-instance data to the render thread (`ProvidePerInstanceDataForRenderThread`); the render-thread rules of this skill apply to it.
- `ue-serialization-savegames` - `AsyncSaveGameToSlot` serializes on the game thread, writes on a background task and calls its delegate on the game thread; use it instead of a hand-made save thread.
