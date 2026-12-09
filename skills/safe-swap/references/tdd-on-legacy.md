# Test-driven work on legacy code

Use the `tdd` skill for the base loop: a failing test, the smallest code that passes, then refactor. This file adds only what legacy code changes in that loop. (WELC ch 8)

## The extended loop

**When:** the type you must change exists, has no tests, and you can get it into a harness.

**Procedure:**

0. Get the type under test. Use `characterization-tests` to pin what it does now, and `seams-and-dependency-breaking` if it does not run in a harness. Check: the characterization tests pass, and a deliberate break of each change point fails 1 of them.
1. Write a failing test for the new behavior. Check: it fails at an assertion, for the reason you expect.
2. Make it compile. A stub returns a value that is surely wrong for the test (NaN, an empty list, a sentinel string). Check: the test still fails at the assertion, not at a panic or a compile error.
3. Make it pass. Do not edit old code in this step. Add new code beside it: a copy, a sprout, or a variant type. Check: `git diff` shows no edited line inside the old function bodies, only added lines.
4. Remove the duplication that step 3 made. This step may edit old code, because the tests of step 0 and step 1 protect it. Check: all tests pass, and step 4 is its own structure commit.
5. Go back to step 1 for the next case: an edge case, an error case, the next feature.

**Why safe:** step 3 only adds code, so it cannot change old behavior. Step 4 changes old code only under the tests of step 0. New code and old code are never edited in the same step, and never in the same commit.

**Limits:** step 0 can be the most expensive part. If step 0 is not possible now, use `sprout-and-wrap.md`. A skipped step 4 leaves copies in the code.

**Debt:** none if step 4 runs. Each copy left after step 4 is debt: list it.

Rules inside the loop:

- Do not generalize while a test is red. Write the idea down and finish the current test first. A too-general function too early puts extra parameters on every caller.
- Copy and modify is allowed in step 3: copy a function, rename it, change it until the test passes. Step 4 must then fold the copy back. Extract the shared body into 1 function and make both callers use it.
- In Rust, prefer a wrong value to `todo!()` in a stub. `todo!()` panics, so the test fails for a reason other than the assertion. Assert an error case with `assert!(matches!(result, Err(Error::Empty)))`.
- In TypeScript, a stub returns `NaN` or `[]`. Assert a thrown error with the test framework's throw matcher.

What step 0 usually means:

- Rust: make the struct constructible without I/O, often with a trait for the I/O part.
- TypeScript: inject the module dependency, or replace the import in the test.
- No classes: call the function with controlled inputs and reset the globals it reads.

## Programming by difference

**When:** a type under test needs a variant behavior. You want the new test green fast, and then a clean design chosen under the protection of that test.

**Procedure:**

1. Write a failing test that uses a new variant name in place of the existing type. Check: it fails because the variant does not exist.
2. Add the variant with the least code that the language allows (see "By language" below). It changes only the 1 method that must vary. Check: the new test passes and all old tests pass. Commit.
3. Stop before the next variant. Ask: must 2 variants combine on 1 object? If yes, 1 type per variant cannot express "both" without 1 type per combination. Go on to step 4 now.
4. Fold the variant into the base type under the test. Add a configuration value (in Rust and TypeScript, prefer an enum or a union over a bool) and choose the behavior from it in the base method. Check: all tests pass.
5. Disable the variant override. Run the tests. Check: the variant test still passes. This proves that the base type now covers the variant.
6. Delete the variant type. Change each place that creates it to create the base type with the configuration. Check: a text search for the variant name finds nothing. All tests pass.
7. Clean the base method with extract method under the tests (`long-method.md`). Check: all tests pass.
8. If several configuration values collect, move them into 1 type that answers questions ("what price applies?") and does not only store flags. Check: callers ask the new type, not its fields.
9. Rename that type to what it now is. A good rename changes how every later reader sees the code. Check: the build passes.

**Why safe:** step 2 adds a variant without an edit to existing code paths. The step 1 test then pins the variant through each later restructure. Step 5 proves the fold-in kept the behavior.

**Limits:** a variant made by overriding a concrete method breaks substitution easily (see "The substitution check"). A reader of the base method sees code that does not run for the variant.

**Debt:** until step 6 runs, a variant type that overrides concrete code. Do not stop between step 2 and step 6 unless the change is done and you list the variant as debt.

By language, the least-code variant of step 2:

- Java-like class languages, and TypeScript with `extends`: a subclass that overrides 1 method. Make the method overridable first (`protected`). In TypeScript, turn on `noImplicitOverride` so each override is marked.
- Rust has no inheritance. Use a trait with a default method that the variant type overrides, or a strategy field (`Box<dyn PricePolicy>`). An enum is the natural target of step 4.
- No classes: pass a function or a config record that selects the variant.

Pseudo-code of steps 2 and 4:

```text
# step 2: variant beside the base
class MemberCheckout extends Checkout:
    price(item) = item.list_price * 0.9

# step 4: folded into the base under the same test
Checkout(policy):
    price(item) =
        if policy == Member: item.list_price * 0.9
        else:                item.list_price
```

Rust, the end of step 4. The enum replaces the variant type.

```rust
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PricePolicy { Standard, Member }

pub struct Checkout { policy: PricePolicy }

impl Checkout {
    pub fn new(policy: PricePolicy) -> Self {
        Checkout { policy }
    }

    pub fn price_cents(&self, list_cents: u64) -> u64 {
        match self.policy {
            PricePolicy::Standard => list_cents,
            PricePolicy::Member => list_cents * 9 / 10,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_pays_ninety_percent() {
        assert_eq!(Checkout::new(PricePolicy::Member).price_cents(1000), 900);
    }

    #[test]
    fn standard_pays_list_price() {
        assert_eq!(Checkout::new(PricePolicy::Standard).price_cents(1000), 1000);
    }
}
```

TypeScript, the end of step 4, with a union and an exhaustive check:

```typescript
export type PricePolicy = "standard" | "member";

export class Checkout {
  constructor(private readonly policy: PricePolicy) {}

  priceCents(listCents: number): number {
    switch (this.policy) {
      case "standard":
        return listCents;
      case "member":
        return Math.floor((listCents * 9) / 10);
      default: {
        const never: never = this.policy;
        return never;
      }
    }
  }
}
```

## The substitution check

**When:** a variant type, a decorator or a trait impl changes behavior, and some client holds the base type. That client can get the variant and act wrong with no error.

**Procedure:**

1. For each overridden concrete method (or overridden trait default), list the clients that hold the base type. Check: a search for the base type name and its interface name gives the list.
2. For each client, write what it expects from the base method. Check: the expectation names a value or an effect.
3. If the variant breaks an expectation, it is a substitution risk. Prefer not to override concrete code.
4. If you must override, call the base behavior from the override, so the base effect still happens.
5. If the variant truly differs, normalize (next section).
6. For a trait or interface with several implementations, write 1 shared test function that takes any implementation and asserts the contract. Run it on each one. Check: the shared test passes for every implementation.

**Why safe:** it stops a silent change for clients that do not know the concrete type.

**Limits:** no tool proves substitution. It depends on what each client expects. A characterization test on each client is the only real evidence.

**Debt:** none. It is a check.

Rust, a shared contract test:

```rust
pub trait Queue {
    fn push(&mut self, v: u32);
    fn pop(&mut self) -> Option<u32>;
}

pub struct Fifo(std::collections::VecDeque<u32>);

impl Queue for Fifo {
    fn push(&mut self, v: u32) {
        self.0.push_back(v);
    }
    fn pop(&mut self) -> Option<u32> {
        self.0.pop_front()
    }
}

#[cfg(test)]
fn obeys_queue_contract(q: &mut dyn Queue) {
    assert_eq!(q.pop(), None);
    q.push(1);
    q.push(2);
    assert_eq!(q.pop(), Some(1));
    assert_eq!(q.pop(), Some(2));
    assert_eq!(q.pop(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_obeys_contract() {
        obeys_queue_contract(&mut Fifo(Default::default()));
    }
}
```

## Normalize the hierarchy

**When:** readers cannot tell which body of a method runs, because variants override concrete methods.

**Procedure:**

1. Find each method that a variant overrides while the base also has a concrete body.
2. Make the base method abstract (a required trait method, an `abstract` method), or move its body into a new sibling variant for the default case.
3. Put exactly 1 concrete body in each leaf. Check: the build passes and all tests pass after each move. Commit each move as a structure commit.

**Why safe:** under tests, each move is mechanical. The result: "where is X done?" has 1 answer per type.

**Limits:** a few concrete overrides are fine when they keep substitution. Normalization is a direction, not a rule. Move toward it when you prepare to split responsibilities.

**Debt:** none.

By language: in Rust, a trait with required methods and no defaults is already normal. Defaults that impls override are the case to fix. In TypeScript, use `abstract class` with `abstract` methods and `noImplicitOverride`. With no classes, the same idea is 1 function per variant, chosen in 1 place.

