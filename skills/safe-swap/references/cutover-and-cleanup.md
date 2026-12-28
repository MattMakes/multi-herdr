# Cutover and cleanup

Addition (not in the book). Every section of this file is an addition.

A swap is not done when the new code works. It is done when callers use only the new code, the old path is gone, and nothing temporary is left.

## Rollout

**When:** the new implementation passed the differential run, and the switch can select it.

**Procedure:**

1. Write the rollback before the rollout: the exact action that returns every caller to the old path (flip the switch, revert 1 commit, redeploy the last version). Check: you ran the rollback once in a test or a staging run, and the old path served again.
2. Write the stop signals: the error rate, the latency, the difference count or the test that means "roll back". Check: each signal has a number.
3. If the code runs only on a developer machine or in a library with no deployment, turn the switch on in the default config and run the full test suite and the differential run. Skip to step 6.
4. If the code runs in a service, turn the new path on for a small share first: internal users, 1 instance, or a small percent. Watch the stop signals for the period the task sets.
5. Raise the share in steps. At each step, watch the signals for the same period. On any stop signal, run the rollback, then triage with `differential-runs.md`.
6. When 100% runs on the new path for the agreed period with no rollback, the cutover is complete. Record the date in the output artifact.

**Why safe:** each step exposes few callers, and the rollback is proven before it is needed.

**Limits:** a data format change can make the rollback unsafe after a point. Plan that with expand, migrate, contract (`replace-implementation.md`). A rare input can show up only after the cutover ends.

**Debt:** the old path and the switch, until "Delete the old path" runs.

## Delete the old path

**When:** the cutover is complete, or the change was a sprout, wrap or restructure that left temporary code.

**Procedure:**

1. List each temporary item: the old implementation, the switch and its config entries, the router branches, sensing variables, prefixed names from an extraction, the differential harness and its recorded inputs, shadow calls, deprecated forwarding methods, and tests that only tested temporary code. Check: the list is in the output artifact.
2. Prove that no caller of each item is left (next section). Check: each item has its search results.
3. Delete the items in 1 structure commit, or 1 commit per item if they are large. A switch removal is a structure commit only when the switch is already on everywhere. Check: the build passes and all tests pass.
4. Run the characterization tests from the start of the swap. Check: they pass, and `git diff <start>..HEAD -- '<test file>'...` shows no changed assertion or expected value. For tests inside a code file, read only the hunks inside the test module.
5. Run the dead-code check of the project, if it has one (a compiler warning level, a linter rule, a coverage gap report, an unused-export tool). Check: it reports nothing new in the area.

**Why safe:** each deletion is proven by search and by the same tests that pinned the old behavior.

**Limits:** a caller you cannot see (another repository, a script on a server, a stored job) is not found by a search. For public API, follow the deprecation rules first.

**Debt:** none, when all items are gone. List each item you kept, with the reason.

## Prove that no caller is left

A compiler finds static calls only. Search for each of these too, for each name you delete:

1. Static calls and imports: delete the item and build. Each error is a caller. Check: the build passes after you fix or delete each.
2. The name as text, in every file type: source, tests, config, build scripts, templates, docs, SQL, shell scripts. Use a search that ignores no file type. Check: each hit is a comment, a changelog line, or is removed.
3. Names built at run time: string concatenation that forms the name, `obj[name]`, reflection, `dlsym`, a registry keyed by string. Search for parts of the name too.
4. Dependency-injection containers and plugin registries that bind by name or by type.
5. Serialization by name: a field or variant name that appears in stored data, a wire format or an API schema. Deleting it breaks readers of stored data. Use expand, migrate, contract.
6. Generated code: find the generator input (schema, IDL, macro input) that produces a reference, and change it there.
7. Feature switch names in config files, environment files, deployment manifests and flag services.
8. Tests that refer to the item by name (spies, mocks, fixtures, snapshot files).

Check: each of the 8 searches is in the output artifact with its result, "none" included.

In Rust, also check `#[cfg(...)]` branches the current build does not compile, and macro bodies: the compiler does not check a name inside a branch that is off. Build with each feature combination the project uses. In TypeScript, also check `.js` files, `any` paths and string keys of objects. The type checker does not see them.

When the task is to remove dead code, 2 cases need no decision from somebody else:

- **Only tests call it.** A test is no user. Delete the item and each test that tests nothing else. The done rule allows this test diff: list it. Keep the item only when the project documents it as a test seam, or it is in the public interface of a library.
- **A suppression hides it** (`allow(dead_code)`, an ignore entry of a linter). Delete the suppression. This applies the lint policy and does not change it. Then delete each item that the tool reports, or give it its real condition when only some builds use it (a platform, a feature). An item with a user that the tool cannot see keeps a suppression on that item only, with the reason.

If you still doubt that an item is dead, keep it and name it in the output artifact with the reason.

## Progress measures

Use these when a large class or a long method improves over several tasks. Record the numbers in the output artifact at the start and at the end of each task. Count with a script or a tool, not by eye.

For a long method:

- lines in the method
- the deepest nesting level
- the number of branches (a complexity tool gives this, or count `if`, `match` arms, `case`, loops, `&&`, `||`)
- extracted methods that have tests, against all extracted methods

For a large class:

- methods and fields on the type
- methods that touch fields of more than 1 cluster of the feature sketch
- clients that depend on the whole type, against clients that depend on an interface
- the number of files that change together with this type in the version history over the last N commits

For a swap:

- call sites on the old path, against call sites on the new path
- temporary items still in the code

A number that does not go down over 2 or 3 tasks means the work spreads instead of finishing. Stop and narrow it to the change at hand.
