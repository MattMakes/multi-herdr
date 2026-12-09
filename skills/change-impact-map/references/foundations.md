# Foundations

The short form of the ideas the map rests on. Read this file when you must explain why the map comes before the edit, or when you must decide whether a test is fast enough to run after every step.

## Classify the change by what stays the same (WELC ch 1)

**When to use it.** At the start of every change, before any search. The names "bug fix" and "feature" hide the real question: which behavior changes, which behavior is new, and which behavior must stay the same.

**Procedure.**

1. Name the kind of change: feature, bug fix, refactoring or optimization. Check: 1 word is written in the map under "Change".
2. For each of the 3 dimensions, write whether the change moves it on purpose: structure, behavior, resource use (time, memory). Check: 3 lines, each "moves" or "stays".
   - A refactoring moves structure only.
   - An optimization moves resource use only.
   - A feature adds behavior. A bug fix changes a small part of old behavior.
3. Separate "add behavior" from "change behavior". New code that nothing calls adds no behavior. A new call site to new code adds behavior and can change old behavior a little: a new field in a report changes the layout and the run time. Check: each new call site is a change point in the map.
4. Write the small set of behavior that must change. Then write "all other behavior stays the same". Check: the "Invariant" section of the map names both.

**Why it is safe.** It reads and classifies. It changes no code.

**Limits.** No rule decides whether a side effect counts as behavior: a log line, the render time, the memory peak. Decide it per project from what users and other programs depend on, and write the decision in the map. The classification states an intent. It does not prove that the other dimensions stay the same. The map and the tests do that.

**Debt it leaves.** None.

Language notes:

- Rust: a change in a public type signature, a trait impl, a `Drop` impl or a `Send` or `Sync` bound can change behavior for callers with no change in a function body.
- TypeScript: a type-only change has no runtime effect. A change to a default export, an enum value or a JSON shape does.

## The 3 risk questions (WELC ch 1)

**When to use it.** When a change must keep behavior and a mistake costs much.

**Procedure.**

1. Ask: which changes must I make? Check: the answer is the list of change points.
2. Ask: how will I know that I made them correctly? Check: each new or changed behavior has a planned test.
3. Ask: how will I know that I broke nothing? Check: each effect in the map has a test point that senses it.
4. If you cannot answer question 3, do not shrink the change to avoid the risk. Get the map and the tests. Check: the map has no effect without a test point, or the effect is in "Open risks".

**Why it is safe.** It asks questions only.

**Limits.** More time and more care do not answer question 3. Only feedback from tests answers it.

**Debt it leaves.** None.

## Cover and modify, not edit and hope (WELC ch 2)

**When to use it.** For every change to code with weak tests or no tests.

**Procedure.**

1. Recognize "edit and hope": plan, read, edit, then run the program by hand and look for damage. Its only safety is care.
2. Put tests around the code first (cover). Check: the tests pass on the unchanged code.
3. Edit in small steps. Run the tests after each step. Check: each step ends with a green run.
4. Use the tests to detect change, not to prove that the code is correct. They record what the code does now.
5. Keep the loop short. A test that runs in seconds after each edit is better than a suite that runs overnight.

**Why it is safe.** A failure after a small step points to that step. You can undo the step.

**Limits.** To put the cover in place you often must change the code first (see "The legacy code dilemma" below). The cover senses only the effects that the map found. A missed effect is not covered.

**Debt it leaves.** None. It removes debt.

Language notes:

- Rust: the compiler checks types, borrows and exhaustive matches. It does not detect a changed value.
- TypeScript: `tsc` checks less, because `any`, casts and untyped JSON pass through it.

## The test vise (WELC ch 2)

**When to use it.** To state the job of the tests that the map plans. They hold behavior fixed so that you change 1 piece at a time.

**Procedure.**

1. Write tests that assert the present behavior of the area. These are characterization tests. The skill `characterization-tests` owns them.
2. Make 1 change.
3. Run the tests. A failure outside the behavior you meant to change is an unintended effect. Check: you can name the behavior that each failure shows.
4. Put the tests below the user interface when you can. Tests through the whole program are slow and do not show where the fault is.

**Why it is safe.** It adds tests only.

**Limits.** The vise holds only what the tests sense. An effect that no test senses moves freely. To measure how tight the vise is, use `mutation-testing`.

**Debt it leaves.** None.

## Unit test criteria: fast and local (WELC ch 2)

**When to use it.** To decide whether a test at a test point is fast enough to run after every step. If it is not, the test point needs separation (see `pinch-points.md`).

**Procedure.**

1. Judge a test by 2 qualities: it runs fast, and a failure points to a small area of code.
2. Treat a test that takes 0.1 second or more as slow. 10,000 such tests take close to 17 minutes. Check: time the test.
3. Do not call a test a unit test if it uses a database, the network or the file system, or needs a special change to the environment (an environment variable, a config file, the current directory).
4. Keep those other tests. Put them in a separate group. Check: the fast group runs alone.
5. When a test needs many collaborators and grows slow, make the unit able to start alone in the harness. This work gets harder over time, so do it early.

**Why it is safe.** It classifies tests. It changes no code.

**Limits.** The 0.1-second figure is old. The rule that matters: a test you will run after every small step. Unit tests and integration tests form a range, not 2 boxes.

**Debt it leaves.** None.

Language notes:

- Rust: `cargo test` runs tests in parallel threads in 1 process. A test that sets an environment variable, changes the current directory or writes a `static` can change another test. Treat it as a special change to the environment.
- TypeScript: a test that loads a large module graph or the real `fs` fails the criteria.

## Higher-level tests and test coverings (WELC ch 2)

**When to use it.** When the unit that holds a change point does not start in a harness alone. A test through a caller can hold the behavior of several units.

**Procedure.**

1. Name the change points.
2. Try to create each owning unit in a test. List each argument and collaborator that blocks you. Check: the list is in the map under "Sensing and separation needs".
3. If a unit is hard to create, look for a caller that is easier to create. Test through it.
4. If no caller is easier, break the smallest dependency that blocks you. Use `seams-and-dependency-breaking`.
5. When the higher-level tests pass, use them as cover to make the units testable. Then write unit tests.

**Why it is safe.** The higher-level test adds cover before any edit.

**Limits.** Higher-level tests are slower and show the fault less precisely. They are a first step toward unit tests, not a replacement.

**Debt it leaves.** Slow tests that must later give way to unit tests (see `pinch-points.md`, "Pinch point tests are temporary").

Language notes:

- Rust: a test in `tests/` reaches the public API only. A test in a `#[cfg(test)] mod` inside the file reaches private items. The choice moves the possible test points.
- TypeScript: a test imports exported names only. A function that is not exported is reachable through an exported caller.

## The legacy code dilemma (WELC ch 2)

**When to use it.** When you cannot add tests without a change to the code, and you cannot change the code safely without tests.

**Procedure.**

1. Accept that the first edits happen without tests.
2. Choose the smallest edit that lets a test start: pass only the data the unit needs, or put an interface in front of a hard dependency. The skill `seams-and-dependency-breaking` has the safe procedures.
3. Make each edit mechanical and small, with no other change in the same commit. Check: read the diff before the commit. It changes structure only.
4. Accept a less clean design at the cut: a parameter that only tests use, or an odd split.
5. Write the tests.
6. Later, under the tests, clean the design.

**Why it is safe.** No test protects the first edits. The protection is size: each step is small and mechanical, so a diff review can confirm it. A compiler that checks every call site adds protection.

**Limits.** A first edit can still break behavior. The odd design at the cut can stay forever if nobody returns to it.

**Debt it leaves.** The cut. Record it in the map under "Open risks" so that `safe-swap` cleans it.

## Fake collaborators and mocks (WELC ch 3)

**When to use it.** When an effect leaves to a collaborator that the test cannot read. This is a sensing need. The map only records the need. The skill `seams-and-dependency-breaking` installs the fake.

**Procedure for the map.**

1. Find the line where the effect leaves to the collaborator.
2. Write the effect, the collaborator and the line in "Sensing and separation needs". Check: the entry names the call, not only the type.
3. Write which operations of the collaborator the code calls. Check: the list is short. A short list is a narrow interface for the fake.

**Why it is safe.** The map step only reads.

**Limits.** A test with a fake proves what the code sends to the collaborator. It does not prove that the real collaborator works. It is still a real test: it shows on which side of the boundary a fault is. A mock is a fake that checks its own expectations. A simple fake is enough in most cases.

**Debt it leaves.** None from the map. The fake can drift from the real collaborator later.
