# Kinds of vacuous test

For each kind: what it looks like, how to find it, and the mutation that exposes it. The examples are Rust, but none of the kinds is specific to a language. [Other languages](#other-languages) gives the find and mutation hints for Python, JavaScript or TypeScript, Java and Go.

## 1. No assertion

The test calls the code and ends. It can fail only if the code crashes.

Find: a test body with no assertion and no returned error. Also a test whose only assertion is on the set-up.
Exposes it: replace the body of the function under test with a default value. The test still passes.

## 2. The expected value is computed by the code under test

```rust
let expected = render(&input);
assert_eq!(render(&input), expected);
```

Less obvious: the expected value comes from a helper that the production code also calls. A fault in the helper moves both sides together.

Find: trace where the right-hand side of each assertion comes from. It must come from the test, a fixture or the specification.
Exposes it: any mutation in the shared helper.

## 3. Set, then get

```rust
config.name = "x".into();
assert_eq!(config.name, "x");
```

The test checks the language, not the program.

Find: the asserted place is the place the test wrote, with no production call between that could change it.
Exposes it: delete the production call between the 2 lines, if there is one. Nothing changes.

## 4. Two outputs compared only to each other

```rust
assert_eq!(encode(&a), encode(&a.clone()));
```

If `encode` returns an empty value for everything, both sides are empty and equal.

Find: both sides of the assertion come from production code, and neither is checked against a known value.
Exposes it: replace the body with a constant.

## 5. The expected value is the default

The test expects zero, empty, none, false or "nothing changed". A function that does nothing gives the same result.

Find: the expected value equals what an empty function, or a missing field, would produce.
Exposes it: replace the body with the default. Fix: choose an input whose correct result is not the default.

## 6. A shape check

```rust
assert!(parse(text).is_ok());
assert!(!items.is_empty());
```

A wrong value of the right shape passes.

Find: `is_some`, `is_ok`, `is_none` on a happy path, not-null, a length greater than zero, a type check.
Exposes it: replace the body with a different value of the same type.

## 7. Only the test double is checked

The test asserts that a fake was called, or called a number of times, and never checks an outcome. It breaks on a refactor and passes on a fault that keeps the calls.

Find: every assertion is about a mock, a spy or a recorded call list.
Exposes it: change the value passed along, keeping the call. Fix: assert the result at the boundary; keep a call check only where the call is the contract.

## 8. An assertion that is never reached

The assertion is inside a callback, a loop over a result, or a branch. With the body deleted the callback never runs, the loop has no items, and the test passes.

```rust
for row in load(path) {
    assert_eq!(row.version, 2);
}
```

Find: assertions inside closures, loops and conditionals.
Exposes it: make the production code return an empty collection. Fix: assert the count first.

## 9. An input that nothing depends on

The fixture sets a field, and no assertion would change if that field had another value.

Find: for each value the test sets, ask which assertion reads it, directly or through the code.
Exposes it: drop the production code's use of that field.

## 10. Killed only by a crash

The mutant fails the test by a panic, not by an assertion. The same fault in a form that does not panic would pass.

Find: read the failure output of a kill. In Rust, look for unwrap, expect, an index, an overflow check.
Exposes it: a mutation that returns a wrong value of a valid shape instead of an invalid one.

## 11. The current output, copied

The expected value was pasted from what the code printed. The test detects change, not error. If the code was wrong that day, the test defends the bug.

Find: long literal expected values with no source; a commit that changes code and expected values together with no reason given; snapshot files accepted in bulk.
Exposes it: mutation does not. Compare the expected value with the specification by hand, or with a second, independent way to compute it.
Note: a regression pin is legitimate when it is labelled as one and nobody mistakes it for a statement of correct behaviour.

## 12. A gap in exhaustiveness

The test covers the variants that existed when it was written. A catch-all arm in the test, or a list written by hand, hides a new variant or field.

Find: `_ =>` arms and hand-written lists of fields or variants in tests that claim to cover "every".
Exposes it: add a field or a variant to the production type. The test still compiles and passes. Fix: an exhaustive pattern with no catch-all, or the keys of the serialized value.

## Other languages

| Language | No assertion (kind 1) | A crash, not an assertion (kind 10) | Catch-all (kind 12) | Body to delete with (step 3) | Mutation tool |
|---|---|---|---|---|---|
| Rust | no `assert*!` and no returned `Err` | `unwrap`, `expect`, index, overflow panic | `_ =>` | `Default::default()`, `false`, `true` | `cargo-mutants` |
| Python | no `assert` and no `pytest.raises` | `AttributeError`, `KeyError`, `IndexError`, `TypeError` instead of `AssertionError` | `case _:`, a trailing `else:` | `return None`, `0`, `""`, `[]`, `False` | `mutmut` |
| JavaScript, TypeScript | no `expect(` or `assert` call | `TypeError: Cannot read properties of undefined` instead of a matcher diff | `default:` | `return undefined`, `0`, `""`, `[]`, `false` | StrykerJS |
| Java | no `assert*` call | `NullPointerException`, `ArrayIndexOutOfBoundsException` instead of `AssertionFailedError` | `default ->`, `default:` | `return null`, `0`, `false`, an empty collection | PIT (pitest) |
| Go | no `t.Error*`, `t.Fatal*` or assertion helper | `panic: runtime error` (nil pointer, index out of range) instead of a `t.Errorf` line | `default:` | the zero value of each result | none named here: delete bodies by hand |

## Where the kinds come from

Kinds 1, 4, 5 and 8 are the defects found behind functions whose body could be deleted unnoticed (Vera-Pérez, Danglot, Monperrus, Baudry, EMSE 2019). Kinds 6 and 10 follow from the measurements that null checks are the weakest assertions and that crashes cause a large share of kills (Zhang, Mesbah, ESEC/FSE 2015; Schuler, Zeller, ICST 2011). Kind 11 is the regression oracle of the oracle survey (Barr, Harman, McMinn, Shahbaz, Yoo, IEEE TSE 2015). Kinds 2 and 3 are the same failure seen from the test's side: the expected value depends on the thing it checks. Kinds 7, 9 and 12 come from review practice; no controlled study measures them.
