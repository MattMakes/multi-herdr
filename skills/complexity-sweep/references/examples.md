# Complexity sweep: longer examples

Each example is a real finding from a complexity-sweep gate on this machine. The value is the reported value over the threshold. Each excerpt names its repository, commit and file. "Before" is the source that matches the finding. "After" is read from the landed patch. A `...` line marks code that is left out.

## Nested callback: scopeDepthRatio 2 / 1.5

Before (pi-worker `358cbeb930:src/sandbox/transport.ts`):

```ts
export function kubectlExecSandboxCommand(namespace: string = DEFAULT_SANDBOX_NAMESPACE): SandboxCommandFactory {
  return (podName, container) => [
    "kubectl",
    "exec",
    "-i",
    "-n",
    namespace,
    podName,
    "-c",
    container,
    "--",
    SANDBOX_PI_ENV_PATH,
  ];
}
```

After (pi-worker `55a6e2414f:src/sandbox/transport.ts`):

```ts
function kubectlExecArgv(namespace: string, podName: string, container: string): string[] {
  return ["kubectl", "exec", "-i", "-n", namespace, podName, "-c", container, "--", SANDBOX_PI_ENV_PATH];
}

/** Production seam (spec §3.2): the daemon in the sandbox image, over `kubectl exec -i`. */
export function kubectlExecSandboxCommand(namespace: string = DEFAULT_SANDBOX_NAMESPACE): SandboxCommandFactory {
  return kubectlExecArgv.bind(undefined, namespace);
}
```

## Nested callback inside a browser helper: scopeDepthRatio 3.341 / 1.5

Before (infinite-ruins `ce71a33f84:design/prototype/feel/tools/measure.js`):

```js
function installAuto(opts) {
  const P = window.__proto, S = P.S;
  ...
  function relGain(u) {
    const total = P.totalRated(), n = S.bots.length;
    ...
  }
  ...
  function score(c, r) {
    const hit = Math.pow(2, S.lv.stylus);
    ...
```

After (infinite-ruins `5d2302185b:design/prototype/feel/tools/autoplayer.js`), with each inner function at module scope in its own file:

```js
function installAuto(opts) {
  AUTO.opts = opts;
  window.__log = { nonInt: [], popups: new Set(), stopAt: opts.stopAt || 0 };
  window.__autoStep = autoStep;
}
```

The caller (infinite-ruins `5d2302185b:design/prototype/feel/tools/measure.js`):

```js
function installAuto(page, opts) { return page.evaluate("installAuto(" + JSON.stringify(opts) + ")"); }
```

## Resource lifetime: scopeDepthRatio 1.533 / 1.5

Before (pi-worker `358cbeb930:src/lock.ts`):

```ts
export function acquireProcessLock(lockPath: string): ProcessLock {
  const db = new DatabaseSync(lockPath, { timeout: 0 });
  try {
    db.exec("PRAGMA locking_mode = EXCLUSIVE");
    db.exec("BEGIN EXCLUSIVE");
  } catch (error) {
    db.close();
    if ((error as { errcode?: number }).errcode === SQLITE_BUSY) {
      throw new LockHeldError(lockPath, { cause: error });
    }
    throw error;
  }

  let released = false;
  return {
    path: lockPath,
    release() {
      if (released) return;
      released = true;
      db.exec("ROLLBACK");
      db.close();
    },
  };
}
```

After (pi-worker `55a6e2414f:src/lock.ts`):

```ts
/** Starts an EXCLUSIVE transaction on `db`, or throws `LockHeldError` when another handle holds it. */
function lockExclusive(db: DatabaseSync, lockPath: string): void {
  const error = execOrError(db, "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE");
  if (error === undefined) return;
  db.close();
  const busy = (error as { errcode?: number }).errcode === SQLITE_BUSY;
  throw busy ? new LockHeldError(lockPath, { cause: error }) : error;
}

function heldLock(db: DatabaseSync, lockPath: string): ProcessLock {
  let released = false;
  ...
}
...
export function acquireProcessLock(lockPath: string): ProcessLock {
  const db = new DatabaseSync(lockPath, { timeout: 0 });
  lockExclusive(db, lockPath);
  return heldLock(db, lockPath);
}
```

`lockExclusive` owns the failure handling. `heldLock` owns the release.

## Setup and orchestration: maintainabilityIndex 49.65 / 60, variableSpan 32 / 20

Before (pi-worker `358cbeb930:src/models.ts`):

```ts
export function createOmlxModels(env: OmlxEnv = process.env): MutableModels {
  const baseUrl = env.LITELLM_BASE_URL ?? DEFAULT_LITELLM_BASE_URL;
  const provider = createProvider<"openai-completions">({
    id: OMLX_PROVIDER_ID,
    name: "oMLX via LiteLLM",
    baseUrl,
    auth: {
    ...
    models: [
    ...
    api: openAICompletionsApi(),
  });

  const models = createModels();
  models.setProvider(provider);
  return models;
}
```

After (pi-worker `55a6e2414f:src/models.ts`):

```ts
function omlxProvider(env: OmlxEnv): Provider {
  const baseUrl = env.LITELLM_BASE_URL ?? DEFAULT_LITELLM_BASE_URL;
  return createProvider<"openai-completions">({
    id: OMLX_PROVIDER_ID,
    name: "oMLX via LiteLLM",
    baseUrl,
    auth: omlxAuth(env),
    models: [omlxModel(baseUrl)],
    api: openAICompletionsApi(),
  });
}

/** Models with 1 provider: oMLX through LiteLLM (spec §1.2). */
export function createOmlxModels(env: OmlxEnv = process.env): MutableModels {
  const models = createModels();
  models.setProvider(omlxProvider(env));
  return models;
}
```

## Fake with state and methods in 1 closure: variableSpan 116 / 35, scopeDepthWeightedLoc 248 / 70

Before (pi-worker `358cbeb930:test/fakes/fake-models.ts`):

```ts
export function createFakeModels(scriptedTurns: readonly ScriptedTurn[]): FakeModels {
  const queue = [...scriptedTurns];
  const requests: TranscriptContext[] = [];
  let toolCallCount = 0;
  ...
  const stream = (
    ...
    const step = queue.shift();
    ...
```

After (pi-worker `55a6e2414f:test/fakes/fake-models.ts`):

```ts
/** The scripted turns, consumed 1 per request. */
class FakeScript {
  readonly requests: TranscriptContext[] = [];
  readonly #queue: ScriptedTurn[];
  #toolCallCount = 0;
  ...
  #nextTurn(context: TranscriptContext): FakeTurn {
    const index = this.requests.push(context) - 1;
    const step = this.#queue.shift();
    if (step === undefined) return { error: `fake model: no scripted turn left for request ${index}` };
    return typeof step === "function" ? step(context, index) : step;
  }
  ...
}
...
export function createFakeModels(scriptedTurns: readonly ScriptedTurn[]): FakeModels {
  const script = new FakeScript(scriptedTurns);
  const models = createModels();
  models.setProvider(fakeProvider(script));
  ...
```

When a factory returns an object whose methods share mutable state, use a class or a named state object.

## Multi-phase test: abcScore 36.14 / 30, halsteadEffort 1.329e+04 / 10000

Before (pi-worker `49ad95675b:test/config-and-skills.test.ts`):

```ts
  it("adds, updates, disables and removes repos while keeping the header comments", async () => {
    const header = (await readFile(join(REPO_ROOT, ALLOWLIST_PATH), "utf8")).split("repos:")[0]!;
    let entries: AllowlistEntry[] = [];

    entries = [...entries, { repo: "MattMakes/alpha", enabled: true, notes: "small TS lib" }];
    entries = [...entries, { repo: "MattMakes/beta.js", enabled: true }];
    let raw = serializeAllowlistYaml(entries);
    expect(raw.startsWith(header)).toBe(true);
    ...
    entries = entries.map((e) => (e.repo === "MattMakes/alpha" ? { ...e, enabled: false, notes: "paused: flaky CI" } : e));
    ...
    entries = entries.filter((e) => e.repo !== "MattMakes/beta.js");
    ...
```

After (pi-worker `890119e6a1:test/config-and-skills.test.ts`):

```ts
/** Serializes `entries`, checks the header and returns the entries parsed back. */
async function roundTrip(entries: AllowlistEntry[]): Promise<AllowlistEntry[]> {
  const raw = serializeAllowlistYaml(entries);
  expect(raw.startsWith(await committedHeader())).toBe(true);
  return parseAllowlistYaml(raw);
}
...
it("adds repos and keeps the header comments", async () => {
  expect(await roundTrip([ALPHA, BETA])).toEqual([ALPHA, BETA]);
});
...
it("removes a repo", async () => {
  const entries = await roundTrip([ALPHA_PAUSED]);
  expect(entries).toEqual([ALPHA_PAUSED]);
  expect(isRepoEnabled(entries, "MattMakes/beta.js")).toBe(false);
});
```

## Describe wrapper: scopeDepthWeightedLoc 171 / 70

Before (pi-worker `358cbeb930:test/harness-pienv.test.ts`):

```ts
describe("pi-durable Harness with pi-env over the local sandboxCommand seam", () => {
  let lock: ProcessLock | undefined;
  let sandbox: SandboxExecutionEnv | undefined;

  afterEach(async () => {
  ...
  it("runs read and bash through pi-env, then reopens and resumes the same conversation", async () => {
    const stateDir = join(root, "state");
    ...
```

After (pi-worker `55a6e2414f:test/harness-pienv.test.ts`), with `afterEach` and `it` at top level:

```ts
/** Second process: reopen the same SQLite file and resume. */
async function secondProcess(workspace: Workspace, fake: FakeModels, env: ExecutionEnv, first: FirstRun) {
  const harness = await openHarness(workspace.dbPath, fake, env);
  harness.resume();
  await expectNewRun(await expectStoredConversation(harness, first.conversationId), first.submissionId, fake);
  await harness.close(context);
}
...
it("Harness runs read and bash through pi-env, then reopens and resumes the same conversation", async () => {
  const workspace = await createWorkspace();
  const env = startProcess(workspace);
  const fake = scriptedModels();
  const first = await firstProcess(workspace, fake, env);
  expectSandboxToolResults(fake, workspace.workDir);
  await secondProcess(workspace, fake, env, first);
});
```

## Iteration and aggregation: halsteadEffort 8756 / 5000

Before (infinite-ruins `4a1831afe9:design/prototype/feel/tools/measure.js`):

```js
function longestGap(times) {
  const t = [0, ...times.filter(x => x < WINDOW), WINDOW];
  let gap = 0, at = "";
  for (let k = 1; k < t.length; k++) if (t[k] - t[k - 1] > gap) { gap = t[k] - t[k - 1]; at = t[k - 1].toFixed(1) + "-" + t[k].toFixed(1); }
  return { gap, at };
}
```

After (infinite-ruins `5d2302185b:design/prototype/feel/tools/measure.js`):

```js
function inWindow(x) { return x < WINDOW; }
function gapTo(x, k) { return { gap: this[k] - x, at: x.toFixed(1) + "-" + this[k].toFixed(1) }; }   // this: the next times
function wider(a, b) { return b.gap > a.gap ? b : a; }
function longestGap(times) {
  const t = [0, ...times.filter(inWindow), WINDOW];
  return t.slice(0, -1).map(gapTo, t.slice(1)).reduce(wider, { gap: 0, at: "" });
}
```

## Iteration and aggregation: peakLiveVariables 9 / 7

Before (infinite-ruins `4a1831afe9:design/prototype/feel/tools/measure.js`):

```js
async function pace(browser, errors) {
  const runs = Number(ARG || 13), out = [];
  for (let i = 0; i < runs; i++) {
    const seed = SEED0 + i, before = errors.length;
    const page = await open(browser, errors, seed);
    ...
    await page.context().close();
  }
  ...
```

After (infinite-ruins `5d2302185b:design/prototype/feel/tools/measure.js`):

```js
async function paceRun(browser, errors, seed) {
  const before = errors.length, page = await open(browser, errors, seed);
  ...
  await page.context().close();
  return runRow(seed, errors.length - before, r);
}
...
async function pace(browser, errors) {
  const seeds = Array.from({ length: Number(ARG || 13) }, seedAt);
  const out = await paceRuns(browser, errors, seeds);
  return { summary: summarize(out, errors), runs: out };
}
```

`paceRuns` recurses, and that recursion is not a shape to copy. Keep the I/O sequential. Do not replace a bounded loop with unbounded concurrency to lower a score.

## Policy dispatch: scopeDepthRatio 1.6 / 1.5

Before (infinite-ruins `1afc3a8103:design/prototype/feel/tools/autoplayer.js`):

```js
function specialGain(u, total) {   // nodes the sim values by a rule, not by the income change
  const P = P_();
  if (u.id.startsWith("com-")) return 0.7 * oneMoreBotGain(total);
  if (u.id === "uplink") return P.S.bots.length < P.fleetCap() ? 0.02 : 0.9 * oneMoreBotGain(total);
  if (u.id === "smelter") return P.alloyRated() > 0 ? 0.5 * 0.5 : 0;
  return null;
}
```

After (infinite-ruins `5d2302185b:design/prototype/feel/tools/autoplayer.js`):

```js
function commissionGain(total) { return 0.7 * oneMoreBotGain(total); }
function uplinkGain(total) { return P_().S.bots.length < P_().fleetCap() ? 0.02 : 0.9 * oneMoreBotGain(total); }
function smelterGain() { return P_().alloyRated() > 0 ? 0.5 * 0.5 : 0; }
const SPECIAL_GAIN = { commission: commissionGain, uplink: uplinkGain, smelter: smelterGain };
function specialGain(u, total) {
  const rule = SPECIAL_GAIN[u.id.startsWith("com-") ? "commission" : u.id];
  return rule ? rule(total) : null;
}
```

## Rust test assertions: clippy::cognitive_complexity 65 / 25

`arc_05_context_from_map_env` held every assertion in 1 test body.

Before (multi-herdr `40e144ac^:crates/horch-core/src/runtime/context.rs`):

```rust
    #[test]
    fn arc_05_context_from_map_env() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();

        assert_eq!(ctx.paths.cwd, Some(PathBuf::from("/cwd")));
        ...
        let ctx = RuntimeContext::from_env(&MapEnv::default()).unwrap();
        assert_eq!(ctx.paths.cwd, None);
        ...
```

After (multi-herdr `40e144ac:crates/horch-core/src/runtime/context.rs`):

```rust
    #[test]
    fn arc_05_context_from_map_env() {
        let ctx = RuntimeContext::from_env(&full_env()).unwrap();
        assert_full_paths(&ctx);
        assert_full_bins(&ctx);
        assert_full_settings(&ctx);
        assert_full_inherited(&ctx);
        assert_full_worker(&ctx);

        let ctx = RuntimeContext::from_env(&MapEnv::default()).unwrap();
        assert_default_paths_and_bins(&ctx);
        assert_default_settings_and_rest(&ctx);
    }
```

Each helper checks 1 part of the context. Every assertion stayed.

## Parser artifacts: not a function

These findings pointed at a line that is not a function definition:

- `peakLiveVariables` 9 / 7 labelled `#`: the line was a comment inside a dictionary literal in Python. infinite-ruins `f1acbf8cc0` reworded the comment and moved it above the declaration. No code changed.
- `peakLiveVariables` 7 / 7 labelled `enumerate`: the line was a dictionary comprehension at module scope. multi-herdr `db6e551d` names the list and builds the dictionary with `zip`.
- `peakLiveVariables` 7 / 7 labelled `draw_spray`: the line was a call site, not the definition. 2 rewrites of the real function failed: a helper split (infinite-ruins `e01496f3`) and a tuple packing (infinite-ruins `8c7ff9f9`). The fix named the list that the call passed (infinite-ruins `5d08a62f6e`).

Confirm the line first. Report a parser defect to the orchestrator with the file, the line and the metric.
