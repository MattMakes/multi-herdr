# Deepening

How to deepen a cluster of shallow modules safely, given its dependencies. Assumes the vocabulary in [SKILL.md](SKILL.md): **module**, **interface**, **seam**, **adapter**, **port**.

To **deepen** is to merge shallow modules behind 1 smaller interface. A **cluster** is the set of modules that a caller must know together to do 1 thing. A cluster is a **candidate** when it shows 1 of these signs: a module that only passes calls through, callers that must know several modules to do 1 thing, tests that mock internals. When the task names the candidate, take it. Otherwise choose the one whose deepening takes the most knowledge away from the most callers, and say why in your result.

## Procedure

Goal: the behaviour of the cluster sits behind 1 deep interface, and no behaviour that the old tests proved is lost without a statement.

1. Classify each dependency of the candidate (see Dependency categories). Check: each has exactly 1 category.
2. Place the seam and choose the adapters (see Seam discipline). Check: each port has 2 justified adapters, and a dependency of category 1 or 2 has no port.
3. Build the deepened module and write tests at its interface (see Testing strategy). Check: the tests pass, and each behaviour that an old test asserted is asserted through the interface, or is on a list of behaviours you drop on purpose, each with its reason.
4. Move the callers to the new interface. Check: a search finds no caller outside the deepened module that uses an old module.
5. Delete the old shallow modules, or make them private parts of the new one, and delete their tests, in the same change. Check: the full test suite of the project passes.

Done when the suite passes, no caller uses an old module, and your result states the new interface, the category of each dependency and each dropped behaviour.

When the same check fails 3 times, stop before step 5 and keep the old modules and their tests. Report the step, the failing output and what you tried to whoever gave you the task. With nobody to ask, record it in your result.

## Dependency categories

When assessing a candidate for deepening, classify its dependencies. The category determines how the deepened module is tested across its seam.

### 1. In-process

Pure computation, in-memory state, no I/O. Always deepenable: merge the modules and test through the new interface directly. No adapter needed.

### 2. Local-substitutable

Dependencies that have local test stand-ins (PGLite for Postgres, in-memory filesystem). Deepenable if the stand-in exists. The deepened module is tested with the stand-in running in the test suite. The seam is internal; no port at the module's external interface.

### 3. Remote but owned (Ports & Adapters)

Your own services across a network boundary (microservices, internal APIs). Define a **port** (interface) at the seam. The deep module owns the logic; the transport is injected as an **adapter**. Tests use an in-memory adapter. Production uses an HTTP/gRPC/queue adapter.

Recommendation shape: *"Define a port at the seam, implement an HTTP adapter for production and an in-memory adapter for testing, so the logic sits in one deep module even though it's deployed across a network."*

### 4. True external (mock adapter)

Third-party services (Stripe, Twilio, etc.) you don't control. The deepened module takes the external dependency as an injected port; tests provide a mock adapter. A mock adapter at this seam is correct. A mock of a module's internals is the fault that this skill removes.

## Seam discipline

- **A port needs 2 justified adapters.** The rule, and when a test adapter counts as the second one, is in [SKILL.md](SKILL.md) under Principles. A single-adapter seam is just indirection.
- **A test that runs only on 1 platform or host is a sign that a dependency needs a seam with a test adapter.**
- **Don't expose an internal seam through the interface just because tests use it.**

## Testing strategy: replace, don't layer

- Write new tests at the deepened module's interface first.
- Old unit tests on shallow modules become waste once each behaviour they asserted is asserted through that interface or is dropped on purpose and listed. Delete them then, and not before: steps 3 to 5 of the Procedure give the order and the proof.
- Tests assert on observable outcomes through the interface, not internal state.
- Tests should survive internal refactors, since they describe behaviour, not implementation. If a test has to change when the implementation changes, it's testing past the interface.
