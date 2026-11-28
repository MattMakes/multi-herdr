# Complexity sweep: longer examples

Each example is a real finding from a complexity-sweep gate on this machine, trimmed. The value is the reported value over the threshold. The fix is the change that landed before a zero-finding pass. The gate kept only the first lines of each function, so the rest of each "Before" and each "After" is rebuilt from the landed change.

## Nested callback: scopeDepthRatio 2 / 1.5

Before:

```ts
export function kubectlExecSandboxCommand(namespace: string = DEFAULT_SANDBOX_NAMESPACE): SandboxCommandFactory {
  return (podName, container) => [
    "kubectl", "exec", "-i", "-n", namespace, podName, "-c", container, "--",
  ];
}
```

After:

```ts
function kubectlExecArgv(namespace: string, podName: string, container: string): string[] {
  return ["kubectl", "exec", "-i", "-n", namespace, podName, "-c", container, "--"];
}

export function kubectlExecSandboxCommand(namespace: string = DEFAULT_SANDBOX_NAMESPACE): SandboxCommandFactory {
  return kubectlExecArgv.bind(undefined, namespace);
}
```

## Nested callback inside a browser helper: scopeDepthRatio 3.341 / 1.5

`installAuto` declared the whole autoplayer as inner functions of the function that `page.evaluate` sends to the browser. The fix moved the autoplayer to its own script and kept a small browser entry point. When a function holds inner functions with their own branches, move each one to module scope or to its own file.

## Resource lifetime: scopeDepthRatio 1.533 / 1.5

Before:

```ts
export function acquireProcessLock(lockPath: string): ProcessLock {
  const db = new DatabaseSync(lockPath, { timeout: 0 });
  try {
    db.exec("PRAGMA locking_mode = EXCLUSIVE");
    db.exec("BEGIN EXCLUSIVE");
  } catch (error) {
    db.close();
    throw error;
  }
  return { release() { db.exec("ROLLBACK"); db.close(); } };
}
```

After:

```ts
export function acquireProcessLock(lockPath: string): ProcessLock {
  const db = new DatabaseSync(lockPath, { timeout: 0 });
  lockExclusive(db);
  return heldLock(db);
}
```

`lockExclusive` owns the failure handling. `heldLock` owns the release.

## Setup and orchestration: maintainabilityIndex 49.65 / 60, variableSpan 32 / 20

Before:

```ts
export function createOmlxModels(env: OmlxEnv = process.env): MutableModels {
  const baseUrl = env.LITELLM_BASE_URL ?? DEFAULT_LITELLM_BASE_URL;
  const provider = createProvider<"openai-completions">({
    id: OMLX_PROVIDER_ID,
    name: "oMLX via LiteLLM",
    baseUrl,
    models: [],
  });
  const models = createMutableModels();
  models.register(provider);
  return models;
}
```

After:

```ts
export function createOmlxModels(env: OmlxEnv = process.env): MutableModels {
  const models = createMutableModels();
  models.register(omlxProvider(env));
  return models;
}
```

The provider definition moved into `omlxProvider`. The value is now built where it is used, so its span is 1 line.

## Fake with state and methods in 1 closure: variableSpan 116 / 35, scopeDepthWeightedLoc 248 / 70

`createFakeModels` held a queue, a request list, a counter and a `stream` method in 1 closure. The fix moved the persistent state and its methods into a `FakeScript` class with `#nextTurn` and `#emit`, and the provider metadata into `fakeProvider`. When a factory returns an object whose methods share mutable state, use a class or a named state object.

## Multi-phase test: abcScore 36.14 / 30, halsteadEffort 1.329e+04 / 10000

Before:

```ts
it("adds, updates, disables and removes repos while keeping the header comments", async () => {
  const header = (await readFile(join(REPO_ROOT, ALLOWLIST_PATH), "utf8")).split("repos:")[0]!;
  let entries: AllowlistEntry[] = [];
  entries = [...entries, { repo: "MattMakes/alpha", enabled: true, notes: "small TS lib" }];
  entries = [...entries, { repo: "MattMakes/beta.js", enabled: true }];
  let raw = serializeAllowlistYaml(entries);
  expect(raw.startsWith(header)).toBe(true);
});
```

After: 1 test for each of add, update, disable and remove, and a shared `roundTrip` fixture that serializes, parses and returns the entries.

## Describe wrapper: scopeDepthWeightedLoc 171 / 70

Before:

```ts
describe("pi-durable Harness with pi-env over the local sandboxCommand seam", () => {
  let lock: ProcessLock | undefined;
  let sandbox: SandboxExecutionEnv | undefined;
  afterEach(async () => { await sandbox?.close(); lock?.release(); });
  it("resumes after a restart", async () => { /* 2 processes inline */ });
});
```

After: top-level `afterEach` and `it`, and the 2 processes in named `firstProcess` and `secondProcess` helpers.

## Iteration and aggregation: halsteadEffort 8756 / 5000

Before:

```js
function longestGap(times) {
  const t = [0, ...times.filter(x => x < WINDOW), WINDOW];
  let gap = 0, at = "";
  for (let k = 1; k < t.length; k++) if (t[k] - t[k - 1] > gap) { gap = t[k] - t[k - 1]; at = t[k - 1].toFixed(1) + "-" + t[k].toFixed(1); }
  return { gap, at };
}
```

After: `windowTimes` selects the times, `gaps` returns each `{ gap, at }` pair, and `longestGap` returns `gaps(windowTimes(times)).reduce(wider)`.

## Iteration and aggregation: peakLiveVariables 9 / 7

`pace` ran 13 seeded runs in 1 loop and kept the seed, the error count, the page and the measures live together. The fix extracted 1 run as `paceRun(browser, errors, seed)` and aggregated its results in sequence. Keep the I/O sequential. Do not replace a bounded loop with unbounded concurrency to lower a score.

## Policy dispatch: scopeDepthRatio 1.6 / 1.5

Before:

```js
function specialGain(u, total) {
  const P = P_();
  if (u.id.startsWith("com-")) return 0.7 * oneMoreBotGain(total);
  if (u.id === "uplink") return P.S.bots.length < P.fleetCap() ? 0.02 : 0.9 * oneMoreBotGain(total);
  if (u.id === "smelter") return P.alloyRated() > 0 ? 0.5 * 0.5 : 0;
}
```

After: a map from item id to a named scoring function, 1 lookup, and the `com-` prefix kept as an explicit branch.

## Rust test phases: clippy::cognitive_complexity 65 / 25

A test started a fetch, polled a deadline, terminated the process and asserted the rescue queue in 1 body. The fix split it into `start_fetch`, `wait_for_termination` and `assert_rescue_runs`. Every assertion stayed.

## Parser artifacts: not a function

These findings pointed at a line that is not a function definition:

- `peakLiveVariables` 9 / 7 labelled `#`: the line was a comment inside a dictionary literal in Python. The fix moved the comment above the declaration. No code changed.
- `peakLiveVariables` 7 / 7 labelled `enumerate`: the line was a dictionary comprehension at module scope.
- `peakLiveVariables` 7 / 7 labelled `draw_spray`: the line was a call site, not the definition. 2 structural rewrites of the real function failed. A tuple-packing attempt also failed.

Confirm the line first. Report a parser defect to the orchestrator with the file, the line and the metric.
