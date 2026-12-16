# Test code: harness, substitutes, names, location and speed

This file covers the shape of the test code that holds the characterization tests. Sources are chapters 5, 7 and 18 of the book.

Before you add any test tool, library or framework, obey the dependency rules of the project. Use the harness the project already has. Where the project forbids or restricts new dependencies, write the small helpers in this file by hand. Test code follows the project's rules and `code-standard`, the same as product code.

## 1. Harness structure (WELC ch 5)

**When to use it.** Always. It decides whether 1 test can affect another.

**Procedure.**

1. Use the harness of the project, in the language of the code. Check: an existing test runs with the project's test command.
2. Make each test build its own fixture. Check: each test passes when run alone, by name.
3. Put shared setup in a helper that returns a fresh fixture. Put cleanup in a teardown step or in a value that cleans up when it goes out of scope.
4. Group the tests so you can run the characterization tests of 1 area on their own. Check: 1 command runs only that group.
5. Use the same harness for larger tests, such as a golden master. The harness does not care about test size.

**Why it is safe.** Isolation stops 1 test from changing what another test sees. A failure then has 1 cause.

**Limits.** The harness cannot reset global state: statics, singletons, environment variables, the current directory, files in a fixed path. Pass these in as parameters, or reset them in each test, or run those tests in series.

By language:

- Rust: a `#[test]` function registers itself. There is no setup method: write a function or a builder that returns a fresh fixture, and use `Drop` for cleanup. Tests run in parallel threads by default, so shared process state breaks isolation. A `#[cfg(test)] mod tests` in the source file holds unit tests. The `tests/` directory holds integration tests, which see only the public interface.
- TypeScript: Jest, Vitest and `node:test` have `beforeEach` and `afterEach`. Module-level state survives between the tests of 1 file. Reset it in `beforeEach`.
- C: small macro harnesses. Shell: `bats`. A test is a function.

## 2. Fakes and mocks (WELC ch 5, ch 7, ch 18)

**When to use it.** The code under test calls a collaborator that is slow, has side effects, or needs a database, a network or hardware.

**Procedure.**

1. Break the dependency so that the code depends on an interface: a trait, an interface type, a function parameter. Use `seams-and-dependency-breaking` for this step. Check: the code compiles with the interface, and the old tests pass.
2. Write a substitute that implements the interface and returns the values the test needs.
3. Pass the substitute to the code under test.
4. If the test must check what the code sent to the collaborator, let the substitute record each call. Assert on the record after the call.

**Fake or mock.** The book uses "mock object" for any substitute. The distinction below is an Addition (not in the book).

- A **fake** is a small working implementation, for example an in-memory store. The test asserts on the outcome: the state of the fake after the call.
- A **mock** has preset expectations on the calls it gets: which method, how often, in which order.

For characterization before a refactor, prefer fakes and assert on outcomes. A mock pins the internal call sequence. A refactor that changes internal calls and keeps the outcome then fails the test, and the test stops being useful exactly when you need it. Pin a call sequence only when the sequence is the behavior, for example the requests sent to an external service.

**Why it is safe.** The code under test sees only the interface. The substitute removes the side effects, so the test is fast and repeatable.

**Limits.** A fake can drift from the real collaborator. The test then passes and production fails. Keep 1 test that runs the real collaborator where the project allows it, or a contract test that runs the same checks against the fake and the real one.

**Debt.** The fake is code to keep in step with the interface.

Rust. A trait, a fake that records calls behind `&self` with `RefCell`, and a test that asserts on the outcome:

```rust
use std::cell::RefCell;

pub trait Display {
    fn show(&self, text: &str);
}

pub struct Checkout<'a> {
    display: &'a dyn Display,
    total_cents: u32,
}

impl<'a> Checkout<'a> {
    pub fn new(display: &'a dyn Display) -> Self {
        Checkout { display, total_cents: 0 }
    }

    pub fn scan(&mut self, cents: u32) {
        self.total_cents += cents;
        self.display.show(&format!("{}.{:02}", self.total_cents / 100, self.total_cents % 100));
    }
}

#[derive(Default)]
pub struct FakeDisplay {
    pub shown: RefCell<Vec<String>>,
}

impl Display for FakeDisplay {
    fn show(&self, text: &str) {
        self.shown.borrow_mut().push(text.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_shows_running_total_after_each_scan() {
        let display = FakeDisplay::default();
        let mut checkout = Checkout::new(&display);
        checkout.scan(250);
        checkout.scan(5);
        assert_eq!(*display.shown.borrow(), vec!["2.50", "2.55"]);
    }
}
```

Use `Mutex` instead of `RefCell` when the fake crosses threads. A mock library such as `mockall` is a new dependency; the fake above needs none.

TypeScript. An object literal that satisfies the interface is a fake with no library:

```typescript
import assert from "node:assert/strict";

export interface Display {
  show(text: string): void;
}

export function makeCheckout(display: Display) {
  let totalCents = 0;
  return {
    scan(cents: number): void {
      totalCents += cents;
      display.show((totalCents / 100).toFixed(2));
    },
  };
}

export function characterizeCheckout(): void {
  const shown: string[] = [];
  const fakeDisplay: Display = { show: (text) => shown.push(text) };
  const checkout = makeCheckout(fakeDisplay);
  checkout.scan(250);
  checkout.scan(5);
  assert.deepEqual(shown, ["2.50", "2.55"]);
}
```

`vi.fn()` in Vitest and `jest.fn()` in Jest give a recording mock. Assert on its recorded calls as an outcome, not with preset expectations.

In code with no classes, pass a function as the collaborator. In C, a substitute function linked at build time replaces the real one; `seams-and-dependency-breaking` covers link seams.

## 3. Names and layout (WELC ch 18)

**Procedure.**

1. Name each test for the fact it records: `<condition>_<result>`, for example `zero_quantity_renders_empty_string`. Add the prefix `suspicious_` for a behavior that looks like a bug.
2. Name each fake `Fake<Name>`, for example `FakeDisplay`. All fakes then sort together.
3. Name each test-only implementation that replaces 1 method of a real type `Testing<Name>`. In Rust, this is a test-only type that implements the same trait.
4. Name test files and groups after the code they test, so a reader moves from the code to its tests in 1 step. Follow the convention the project already uses. Check: the new names match the pattern of the existing tests.

Rust: `#[cfg(test)] mod tests` in the same file for unit tests, `tests/<area>.rs` for integration tests. TypeScript: `<name>.test.ts` next to `<name>.ts`. C: `<name>_test.c`.

## 4. Location (WELC ch 18)

**Procedure.**

1. Put the tests next to the code, in the place the project's convention uses. Check: an existing test of a neighbor module is in the same kind of place.
2. Keep test code out of the shipped artifact. Rust: `#[cfg(test)]` code is not in a release build, and `tests/` is not in the library. TypeScript: the build excludes `*.test.ts` through the `tsconfig` `exclude` list or the bundler config. Check: the build config excludes the test files.
3. Do not separate tests from code for looks. Each extra step between a file and its tests makes people write fewer tests.

## 5. Feedback time (WELC ch 7)

**When to use it.** Before you start the record loop, and again when the loop feels slow. The record loop runs the tests many times, so the time per run decides the cost of the whole skill.

**Procedure.**

1. Measure the time from an edit to a test result for the area. Check: a number in seconds, with the command.
2. The target is less than 10 seconds to compile and test the module you work on. Less than 5 seconds is better.
3. Run only the tests of the area. Rust: `cargo test -p <crate> <test-name-filter>`, or `--test <file>` for 1 integration test file; `cargo check` gives type errors faster than a test build. TypeScript: `vitest run <file>` or `vitest` in watch mode, `jest <file>`, `node --test <file>`. Check: the time drops.
4. If the module does not compile or run alone, each obstacle is a dependency to break. Use `seams-and-dependency-breaking`.
5. If 1 type is too hard to isolate, test a larger part at a pinch point with a golden master. See [golden-master.md](golden-master.md).
6. If the build itself is slow, cut build dependencies (section 6).

**Limits.** Code with heavy computation stays slow even when isolated. Isolation of a large type can be a large effort, but you pay it once per area.

## 6. Build dependencies (WELC ch 7)

**When to use it.** A change to 1 file makes much other code rebuild, and the build is the slow part of the feedback loop.

**Procedure.**

1. Put the cluster you work on in a test harness first.
2. Find the concrete types that the cluster depends on, and the outside code that depends on the cluster.
3. Make each side depend on an interface instead of the concrete type: extract an interface, or extract an implementer (rename the concrete type and give the old name to the interface, so callers keep the name). The procedures are in `seams-and-dependency-breaking`.
4. Pass fakes of those interfaces in the tests.
5. Move the cluster into its own build unit only if the project's rules allow a new module, package or crate. Check: the rule, or an approval from the project owner.

**Why it is safe.** Extract interface changes which declaration a caller names, not what the code does.

**Limits.** A full build gets slightly slower, because there are more files. The average build gets faster. More interfaces make the code a little harder to navigate.

By language: in Rust the compilation unit is the crate, so the firewall needs a crate boundary, and a `dyn Trait` parameter isolates more than a generic one, because generic code compiles again in each crate that uses it (Addition (not in the book)). In TypeScript, `tsc` project references and `import type` reduce what rebuilds. In C, a header with function declarations and an opaque struct pointer is the firewall.

## 7. Table-driven tests (WELC ch 5)

The book describes FIT and Fitnesse: tables of inputs and expected outputs in a document, run by an adapter. Use the same idea in the unit harness (Addition (not in the book)):

1. Write the cases as a table: 1 row per input, with the recorded output.
2. Loop over the rows in 1 test, and put the row input in the assertion message. Or generate 1 test per row, so each row reports alone.
3. Fill the expected column with the record loop.

Rust: an array of `(input, expected)` tuples in a loop, with the input in the `assert_eq!` message. TypeScript: `it.each` or `test.each` in Jest and Vitest, or a `for` loop over an array with `node:test`. A golden file per row is the nearest match to the book's table documents for characterization.
