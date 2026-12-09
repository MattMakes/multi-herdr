# Test points and pinch points

How to turn the effect sketch into a short list of places to test. Read this file at procedure steps 6 to 9.

A **test point** is a place where a test can detect an effect (the book says interception point). A **pinch point** is a test point where a few tests detect the effects of many change points (WELC ch 12).

## 1. Find the test points (WELC ch 12)

**When to use it.** After the effect sketch is written.

**Procedure.**

1. Read each line of the effect sketch.
2. Mark each source or target that a test can read: a public function result, a value a test can inspect after a call, an output a test can capture.
3. Remove each mark that a test cannot reach (a private field with no reader that a test can call).
4. Remove each mark that senses only the new structure. A test of a new helper cannot show that the old result stayed the same. Use a point that reads the old result.
5. Write the remaining marks as candidate test points. Check: each change point has at least 1 candidate downstream of it.

**Why it is safe.** It reads.

**Limits.** In code with no natural seams, a usable test point can need much dependency breaking. Record that need (section 5).

**Debt it leaves.** None.

What a test point is, by language:

- Rust: a `pub` function or method, a trait method, a value received from a channel, a captured writer passed in as `&mut dyn Write`.
- TypeScript: an exported function or method, an emitted event, a resolved promise, a callback passed in.
- A language with no classes: a function that returns a value, or a global that the test reads after a call.

## 2. Prefer a test point close to the change point (WELC ch 12)

**When to use it.** To choose between a near candidate and a far candidate.

**Procedure.**

1. For each candidate, count the arrows from the change point along the sketch. Each arrow is a link in the claim "A changes B, B changes C, the test reads C".
2. Prefer the candidate with the fewest arrows. The claim is easier to check, and the test is usually easier to set up.
3. If a far candidate covers many change points, consider it as a pinch point (section 3).
4. Do not choose a far caller only because a test there would be nice to have. Test a far caller when you change it.

**Why it is safe.** It reads.

**Limits.** A near test point covers 1 change only. For a cluster of changes, a far pinch point can be better.

**Debt it leaves.** None.

## 3. Find a pinch point (WELC ch 12)

**When to use it.** When the change touches several closely related units, and a test of each unit alone costs much.

**Procedure.**

1. Use the sketch for all of the change points together.
2. Look for a narrowing: 1 function, or a few, that every effect passes through.
3. Ignore clients of a changed unit that do not read what the change alters. The change points decide the pinch point, not the type.
4. If the effects leave through 2 separate exits, take the pair as the pinch point. 2 functions are still fewer than the many that change.
5. For each candidate, run the break check of section 6 in your head: if I break this change point, does a test here fail? Check: each change point has "yes" and the arrow chain that proves it.
6. Write the chosen pinch point and the change points it covers.

**Why it is safe.** It reads.

**Limits.** A pinch point that senses every effect in principle can still make some effects hard to see in a test. Mark those effects as weak and plan a closer test for them.

**Debt it leaves.** Pinch point tests are slow and wide. See section 7.

Where a pinch point usually is:

- Rust: a public function at the top of a module, a command handler, or a trait method that every path calls.
- TypeScript: an exported entry function, a route handler, or a reducer.
- A language with no classes: 1 top-level function per command.

## 4. When no pinch point exists (WELC ch 12)

**When to use it.** When the sketch is a wide tangle with no narrowing.

**Procedure.**

1. Take fewer change points. Find a pinch point for 1 or 2 of them at a time. Check: the map lists the change points in groups, each with its own pinch point.
2. Look for shared use. A function with 3 callers can still be used in 1 way only.
3. If all callers use a function the same way, with comparable values, a test at 1 caller can be enough. Do not judge this alone by reading. Check it with the break check of section 6: break the shared function and confirm that the test at the 1 caller fails. Then compare the arguments each caller passes. Write both results in the map.
4. If the callers use the function in different ways, test at each caller.
5. If nothing narrows, test each change point as close to it as you can.

**Why it is safe.** It reads. The break check is reverted.

**Limits.** Step 3 is a judgment. The break check proves that the test can fail for 1 fault. It does not prove that the callers stay comparable in the future.

**Debt it leaves.** More tests than with a pinch point.

## 5. Sensing and separation needs (WELC ch 3)

**When to use it.** For each chosen test point.

**Procedure.**

1. Try to run the code at the test point in a test harness. A scratch test that only calls the function is enough. Check: the scratch test builds and runs, or you have the error.
2. If the code cannot run at all in a test, write **separation**. Typical causes: a constructor that opens a database, a socket, a device or a file; a large graph of objects; a global that must be set up first.
3. If the code runs but the test cannot read the effect, write **sensing**. Typical causes: the effect goes to a screen, a socket, a file, a log, or a private collaborator.
4. Write **both** when both apply. They often do.
5. Write **none** when a plain test can call the point and read the effect.
   - Code that uses the file system, a local database file or a child process can still run in a test with a temporary directory. Write **none** and add "slow group: <resource>". The test goes in the separate group of `foundations.md`, "Unit test criteria". Write **separation** only when the code cannot be pointed at a temporary resource: a fixed path, a real network host, a device.
6. For each need, name the exact line or type that blocks the test. Check: each entry names a line, not only a type.
7. Delete the scratch test. Check: the working tree has no scratch file.

**Why it is safe.** It reads, and the scratch test is deleted.

**Limits.** The book gives no order when both needs apply. A common order: separation first, because sensing needs a running test.

**Debt it leaves.** None. The skill `seams-and-dependency-breaking` acts on each need.

## 6. Rank the effects and verify the map

### Rank the effects

Addition (not in the book).

1. For each effect, rate the likelihood that the change alters it: high, medium or low. A direct arrow from a change point is high. A long chain is lower.
2. Rate the cost if it breaks: high (data loss, wrong money, a security check, a format another program reads), medium (a wrong result that a user sees), low (a log text).
3. Rank by likelihood times cost. Check: each effect in the map has a rank.
4. Plan tests in rank order. When time is short, the bottom of the list goes to "Open risks", never to silence.

### The break check

Use this check to confirm that a test at a test point can fail when a change point breaks (WELC ch 12).

1. Make a small, deliberate break at the change point: invert a condition, change a constant, return a default.
2. Run the test at the test point.
3. Confirm that the test fails at an assertion about the effect. A crash or a timeout is not a pass of this check.
4. Revert the break. Check: the diff of production files is empty.

Before tests exist, the map cannot run this check. Write it as a row for `characterization-tests` to run: the change point, the break, the test point, the expected failure. Use the break check always for a long chain of arrows or for a "test at 1 caller" decision. To do it for many breaks, use `mutation-testing`.

## 7. Pinch point tests are temporary (WELC ch 12)

**When to use it.** To plan the life of the tests that the map asks for.

**Procedure.**

1. For existing code, write the tests at the pinch point first. They make the area safe to change.
2. While you work in the area, write narrower tests for each unit you touch.
3. When the narrower tests sense the same effects, delete the pinch point tests. Check: the break check of section 6 still fails a narrower test for each change point.
4. For new code, test each unit alone. Use fakes for collaborators.
5. When a unit test grows into a small integration test, the unit under test is too large. Record it for a split.

**Why it is safe.** Step 3 removes cover only after the break check shows that other tests sense the same effects.

**Limits.** No measure says exactly when narrower tests cover the area. The break check per change point is the practical measure.

**Debt it leaves.** Until step 3, slow and wide tests. Record them in the map.

## 8. Judge the design with the sketch (WELC ch 12)

**When to use it.** After the map, to note where the design can improve. It does not change the map.

**Procedure.**

1. Treat a pinch point as a natural boundary. When a result is wrong, the cause is inside it or in its input.
2. For a large unit, read the sketch and ignore the names. Look for a group of functions and fields that connects to the rest through a few functions only.
3. Name the group. The name is a candidate for a new type or module.
4. Write the candidate in the map under "Open risks" as a design note for `safe-swap`.

**Why it is safe.** It reads. A split is a later change under tests.

**Limits.** This is design advice. A boundary can be wide.

**Debt it leaves.** None.

### Feature sketch (WELC glossary)

A feature sketch shows use, not change. Write 1 line `function -> field or function` for each use inside a large unit. Groups in it are candidates for a split, like section 8. In Rust, include every `impl` block and trait impl of the type. In TypeScript, functions that share 1 module state count as 1 unit.

### Coupling count (WELC glossary, ch 16)

To judge the risk of an extraction with no tests, count the values that go in (parameters) and add 1 if the block returns a value. Prefer a low count. Count a `&mut` parameter in Rust, and a mutated object argument in TypeScript, as both in and out.
