# The record loop and how to widen it

This file holds the core techniques of the skill: the record loop, how to choose cases, and how to prove that a test runs the lines you will change. Sources are chapter 13 of the book unless a line says otherwise.

The example code in this file is one legacy function. The same function appears in Rust and in TypeScript.

```rust
pub fn line_total(qty: u32, unit_cents: u32, discount_pct: f64) -> String {
    if qty == 0 {
        return String::new();
    }
    let gross = qty * unit_cents;
    let net = (gross as f64 * (1.0 - discount_pct / 100.0)) as u32;
    format!("{qty} x {unit_cents} = {net}")
}
```

```typescript
export function lineTotal(qty: number, unitCents: number, discountPct: number): string {
  if (qty === 0) {
    return "";
  }
  const gross = qty * unitCents;
  const net = Math.trunc(gross * (1 - discountPct / 100));
  return `${qty} x ${unitCents} = ${net}`;
}
```

## 1. The record loop (WELC ch 13)

**When to use it.** You must change code that has no tests, and nobody can say exactly what it does. Documents and specifications describe intent. Users depend on what the code does, and that can differ from the intent.

**Procedure.**

1. Put the unit in a test harness. Call it with no setup or with the simplest setup that runs. Check: the test compiles and the call runs. If it does not run, go to `seams-and-dependency-breaking` and come back.
2. Write an assertion with an expected value that you know is wrong, for example `"zzz"` or `-999`. Check: you can say why the value cannot be the real output.
3. Run the test. Check: it fails at your assertion, not at a panic, an exception or a setup error.
4. Read the actual value in the failure message. That value is the present behavior for this input.
5. Replace the wrong value with the actual value. Copy it from the output. Do not type it from memory. Check: the test passes.
6. Name the test for the fact it records, for example `seven_items_at_ten_percent_truncates_to_12593`. Check: a reader learns the behavior from the name alone.
7. Change the input or the setup to reach a different behavior. Go back to step 2.
8. Stop by the stop rule in [stop-rule-and-coverage.md](stop-rule-and-coverage.md).

Never write the value you believe is right. A believed value turns the test into a specification test. If it fails, you learn nothing about the present code, and you are tempted to "fix" the code during a refactor.

**Why it is safe.** The loop adds test code only. The expected values come from the code itself, so the tests pass on the code as it is. After this, an edit that changes behavior fails a test.

**Limits.**

- The tests pin bugs too. A test that pins a bug is still a correct characterization test. See section 6.
- The input space has no end. You need the stop rule to finish.
- To get the code into a harness can cost more than all the tests. That work belongs to `seams-and-dependency-breaking`.
- A value that holds the time, a random number, an id, an address or a hash order changes on each run. Make it stable first. See [nondeterminism.md](nondeterminism.md).

**Debt.** None in production code. The tests can pin internal detail that a later design change makes stale. See [life-cycle.md](life-cycle.md).

Pseudo-code:

```text
test "probe":
    result = line_total(7, 1999, 10.0)
    assert result == "zzz"          # run: fails, prints "7 x 1999 = 12593"

test "seven items at ten percent truncates to 12593":
    assert line_total(7, 1999, 10.0) == "7 x 1999 = 12593"
```

Rust. `assert_eq!` prints both sides, so step 4 needs no extra tool. The first run of the probe printed `left: "7 x 1999 = 12593"`.

```rust
pub fn line_total(qty: u32, unit_cents: u32, discount_pct: f64) -> String {
    if qty == 0 {
        return String::new();
    }
    let gross = qty * unit_cents;
    let net = (gross as f64 * (1.0 - discount_pct / 100.0)) as u32;
    format!("{qty} x {unit_cents} = {net}")
}

#[cfg(test)]
mod tests {
    use super::line_total;

    #[test]
    fn zero_quantity_renders_empty_string() {
        assert_eq!(line_total(0, 1999, 10.0), "");
    }

    #[test]
    fn seven_items_at_ten_percent_truncates_to_12593() {
        assert_eq!(line_total(7, 1999, 10.0), "7 x 1999 = 12593");
    }

    #[test]
    fn suspicious_discount_over_100_percent_saturates_to_zero() {
        assert_eq!(line_total(1, 100, 150.0), "1 x 100 = 0");
    }
}
```

TypeScript, with `node:test` and `node:assert`. Jest and Vitest work the same way: `expect(x).toBe("zzz")` prints the actual value. Their snapshot functions automate steps 2 to 5, with the risks in [golden-master.md](golden-master.md).

```typescript
import { test } from "node:test";
import assert from "node:assert/strict";

function lineTotal(qty: number, unitCents: number, discountPct: number): string {
  if (qty === 0) {
    return "";
  }
  const gross = qty * unitCents;
  const net = Math.trunc(gross * (1 - discountPct / 100));
  return `${qty} x ${unitCents} = ${net}`;
}

test("seven items at ten percent truncates to 12593", () => {
  assert.equal(lineTotal(7, 1999, 10), "7 x 1999 = 12593");
});

test("suspicious: discount over 100 percent gives a negative total", () => {
  assert.equal(lineTotal(1, 100, 150), "1 x 100 = -50");
});
```

The 2 languages differ at the last test. Rust `as u32` saturates a negative float to 0. TypeScript `Math.trunc` keeps `-50`. A port from one language to the other changes this behavior silently. Only a characterization test with this input detects it.

Code with no classes (C, shell, a functional language): the unit is a function or a script. The loop is the same. For a script, record stdout, stderr and the exit code, and compare all 3.

## 2. Questions and the stop rule (WELC ch 13)

**When to use it.** You have some tests, and you must choose which cases matter.

**Procedure.**

1. Read the code. A characterization test is not a black-box test. Check: you can name each branch in the area you will change.
2. Write 1 test for each question you have about the behavior. A test is a question to the code. Check: each open question has a test or a note that says why it has none.
3. Continue until you can say what the code does in the area of the change.
4. Run the stop rule: list the planned edits, list the mistakes each edit can make, and prove that a test catches each mistake. The full procedure is in [stop-rule-and-coverage.md](stop-rule-and-coverage.md).

**Why it is safe.** No production edit happens. The protection is exactly as wide as the planned change.

**Limits.** Behavior outside the change stays unpinned. If the plan changes, run the stop rule again.

## 3. The Method Use Rule (WELC ch 13)

**When to use it.** New code will call an existing function, and that function has no tests.

**Procedure.**

1. Search for tests of the function. Check: a search for its name in the test files.
2. If none exist, write characterization tests for it with the record loop.
3. Pin the edges your new call relies on: empty input, absent values, the error path. Check: each assumption that the new caller makes has a test.

**Why it is safe.** It adds tests only. It makes the assumptions of the caller explicit before new code depends on them.

**Limits.** It costs time on each new use. Apply it to the calls inside the change, not to every call in the project.

It applies in the same way to a method, a trait method, a free function and an exported module function.

## 4. Four heuristics for a whole class or module (WELC ch 13)

**When to use it.** The change touches a whole type or module, and you must decide what to test in it.

**Procedure.**

1. State in 1 sentence what the type does. Write a test for the simplest thing it does. Check: that test passes.
2. Find tangled logic that you do not understand. Add a sensing variable (section 9) and prove which part runs. Check: the sensing assertion passes for the input you chose.
3. For each responsibility you find, list what can go wrong with it. Write a test that makes each of those things happen. Check: each item on the list has a test.
4. For each input, test the extreme values. Check: each input has its extremes in a test or a reason why not.
   For each comparison with a constant or a threshold in the code (`x - last <= TOLERANCE`), test the value at the boundary and 1 step past it on each side. For each fallback (`unwrap_or`, `??`, a default `match` arm, a `catch` that returns a default), find an input that reaches it, or prove that none can and record the reason.
5. Find the invariants: conditions that stay true for the whole life of the object or data structure. Write tests that check them after each public operation. Check: each invariant has an assertion.

Extreme values by language:

| Language | Extreme values to try |
|---|---|
| any | zero, negative, empty, 1 element, maximum, minimum, very large, absent |
| Rust | `i32::MAX`, `u32::MAX`, `usize` overflow (it panics in a debug build and wraps in a release build), empty `Vec`, empty `&str`, non-ASCII UTF-8, `f64::NAN` |
| TypeScript | `NaN`, `Infinity`, `-0`, `undefined` versus `null`, `""`, numbers above `Number.MAX_SAFE_INTEGER`, an array with holes |

In Rust, many invariants live in the type system already, for example a newtype with a private field. Test the invariants that the types do not express.

In code with no classes, "class" means a module or a group of functions that share 1 data structure. An invariant is a condition on that data structure.

**Why it is safe.** Steps 1 to 4 add tests only. Step 5 can need a refactor to see an invariant. Do that refactor only after the tests of steps 1 to 4 exist, or with the edit disciplines in `seams-and-dependency-breaking`, file `references/safe-edit-disciplines.md`.

**Limits.** The heuristics give no count. Use the stop rule.

## 5. Tests as documentation (WELC ch 13)

**When to use it.** Always. The characterization tests are the only record of the real behavior.

**Procedure.**

1. Put the tests that show the main purpose first.
2. Put the tests of odd or surprising behavior after them.
3. Record each discovery as a test, not as a note. Check: each fact in your report about the behavior points to a test name.
4. Group the tests by behavior: a `mod` per group in Rust, a `describe` block in TypeScript.

**Limits.** Rust runs tests in parallel threads, and many runners shuffle. The order in the file is for the reader only.

## 6. A bug found during characterization (WELC ch 13)

**When to use it.** A recorded value looks wrong.

**Procedure.**

1. Keep the test with the actual value. Do not change it to the "correct" value. Do not delete it.
2. Mark it as suspicious in its name, for example the prefix `suspicious_`. The name is the mark that works in every project. Use a comment or an assertion message only if the comment rules of the project allow it. Check: a search for `suspicious` finds the test.
3. Do not skip it. `#[ignore]` in Rust, `it.skip` and `it.todo` in TypeScript stop the test from protecting the behavior.
4. Report the behavior to the person who owns the decision, with the test name, the input and the actual output.
5. Decide by deployment:
   - The code never ran in production: it is safe to fix the bug, but in a separate behavior commit after the refactor, never in a structure commit.
   - The code is deployed: find out first if a user or another system depends on the behavior. A fix changes what they see. The fix needs a decision from the owner.
6. If a fix is approved, make it as its own behavior commit: change the code and the expected value together, and rename the test without the prefix. [life-cycle.md](life-cycle.md) has the rest.

**Why it is safe.** The suspicious test still pins the behavior, so the refactor cannot change it by accident. The fix happens as its own step with its own decision.

## 7. Targeted testing (WELC ch 13)

**When to use it.** Tests exist for the unit. You must prove that they run the exact lines the change will touch.

**Procedure.**

1. Write the planned change down, for example "extract the discount calculation into a function".
2. Compare the code before and after the change on paper. Mark each line that changes. Check: a list of changed lines.
3. A line that does not change needs no new test.
4. Each line that changes must run in at least 1 test. Choose inputs that drive execution down that branch.
5. For each such test, ask: can this test pass when the branch does not run? Prove the answer with a tool, not by reading. Use 1 of these:
   - a coverage tool (Addition (not in the book)): `cargo llvm-cov` or `cargo tarpaulin` in Rust, `vitest --coverage` or `jest --coverage` in TypeScript.
   - a temporary fault (Addition (not in the book)): put `panic!("probe")` or `throw new Error("probe")` as the first line of the branch. Run the tests. At least 1 must fail with that message. Remove the fault. Check: the diff of production files is empty.
   - a sensing variable (section 9) or a debugger.
6. Check the 2 facts that every refactor must keep: the behavior still exists, and it is still connected to the same caller. A test that calls the extracted function directly proves only the first fact. Keep a test that goes through the original caller.

**Limits.** It needs a clear plan. When the plan changes, the targeted tests can go stale.

## 8. Inputs that exercise each conversion (WELC ch 13)

**When to use it.** The changed path converts a value: float to integer, wide to narrow integer, signed to unsigned, number to string, or the reverse.

**Procedure.**

1. Find each place on the changed path where a value changes type, precision or range. Check: a list of the places. In Rust, search the changed lines for ` as `.
2. Choose inputs that make the value change at that place. For a truncation, use an input with a fraction. Check: you can name the digit that the conversion drops.
3. Get the expected value from the record loop. Then explain it with 1 of these: compute it by hand, step through it in a debugger, prove the path with a sensing variable, or test a smaller extracted piece alone.
4. Prefer 1 test that runs 1 specific path and exercises every conversion on it. This kind of test catches the most refactoring mistakes for its size.

In the example function, the input `(2, 500, 10.0)` gives `"2 x 500 = 900"`. The value 900 has no fraction, so a refactor that rounds instead of truncating still passes. The input `(7, 1999, 10.0)` gives 12593.7 before the cast. Truncation gives 12593 and rounding gives 12594, so a change from truncation to rounding fails the test. A fraction below .5, such as 5397.3, gives the same result for both, so choose the input with the conversion you want to catch in mind.

By language:

- Rust has no implicit numeric conversion. The risk is in `as` casts, which truncate and wrap silently, in `f64 as u32`, which saturates (a negative value gives 0, `NaN` gives 0), and in integer division.
- TypeScript numbers are 64-bit floats. The risks are a `Math.floor`, `Math.round` or `| 0` added during an extract, `+` with a string operand, and `bigint` mixed with `number`.
- C converts implicitly at assignments and at function arguments. This technique matters most there.

## 9. Sensing variable (WELC ch 13)

**When to use it.** You cannot see from outside if a part of a long function runs, or which value it has inside.

**Procedure.**

1. Add a variable that records a fact inside the code, for example "this branch ran". Production code writes it and never reads it.
2. Make it readable from the test.
3. Assert on it in the test. Check: the assertion passes for the input that must reach the branch, and fails for an input that must not.
4. Remove it when the refactor is complete, or when another test proves the same fact. Check: a search for its name finds nothing in production code. A dead-code check of the project fails on a left-over probe.

**Why it is safe.** Production code never reads the variable. The edit itself is an edit with no test, so make it with the edit disciplines in `seams-and-dependency-breaking`.

**Debt.** Test-only code in production files until you remove it.

Rust. A thread-local counter behind `#[cfg(test)]` stays out of a release build. Each Rust test runs on its own thread, so parallel tests do not share the count.

```rust
#[cfg(test)]
thread_local! {
    static BULK_BRANCH_RUNS: std::cell::Cell<u32> = std::cell::Cell::new(0);
}

fn note_bulk_branch() {
    #[cfg(test)]
    BULK_BRANCH_RUNS.with(|c| c.set(c.get() + 1));
}

pub fn price(qty: u32, unit_cents: u32) -> u32 {
    if qty >= 100 {
        note_bulk_branch();
        return qty * unit_cents * 9 / 10;
    }
    qty * unit_cents
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hundred_items_take_the_bulk_branch() {
        assert_eq!(price(100, 10), 900);
        assert_eq!(BULK_BRANCH_RUNS.with(|c| c.get()), 1);
    }
}
```

TypeScript. An exported counter object. Reset it in each test, because module state survives between tests in 1 file.

```typescript
export const probes = { bulkBranch: 0 };

export function price(qty: number, unitCents: number): number {
  if (qty >= 100) {
    probes.bulkBranch += 1;
    return Math.trunc((qty * unitCents * 9) / 10);
  }
  return qty * unitCents;
}
```

A coverage tool or a debugger often replaces a sensing variable today (Addition (not in the book)). Use the variable when the tool is not available or when you need the value at a point, not only the fact that a line ran.

## 10. The 3-step heuristic for the whole job (WELC ch 13)

1. Write tests for the area where you will change code, until you understand its behavior (sections 1, 2 and 4).
2. Look at each specific thing you will change. Write tests for each one (section 7).
3. If you will extract or move code, prove case by case that the behavior exists and that it is connected correctly. Prove that the tests run the code you will move. Exercise each conversion (section 8).

## Tool refactorings and edits with no test

An automated refactoring tool can change behavior. Inline of a call with a side effect is the common case. The checks for a tool, and the disciplines for an edit made before tests exist (one goal per edit, preserved signatures, the compiler as a search tool, a review of each edit), are in `seams-and-dependency-breaking`, file `references/safe-edit-disciplines.md`. This skill does not repeat them.
