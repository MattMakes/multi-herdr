# Long method: break it down safely

A long method is a function so long and tangled that people fear to touch it. This file gives the extraction procedures, the checks a compiler does not do, and the strategy for the order of work. (WELC ch 22, appendix)

## Read the shape first

**When:** before the first extraction in a long method.

**Procedure:**

1. Look at the indentation profile of the method.
2. Bulleted: mostly flat, a sequence of chunks. Expect temporaries declared in 1 chunk and used in a later one. Lean toward "find sequences".
3. Snarled: 1 deep nested block dominates. If you lose track of which block you are in, it is snarled. Lean toward "skeletonize" and sensing variables.
4. Most methods mix both. A long flat part can hide inside deep nesting.

Check: you wrote "bulleted", "snarled" or "mixed" in your notes, with the line ranges of each part.

**Why safe:** read-only. **Limits:** the shapes are not strict. Change the strategy when the extractions show more. **Debt:** none.

In Rust, deep `match` nesting is the usual snarl. In TypeScript, nested callbacks and promise chains are.

## Pick the protection level

| Tests on the method | Refactoring tool | Use |
|---|---|---|
| yes | any | manual extract method (below), or the tool |
| no | yes, trusted for this code | tool-only pass |
| no | no, or not trusted here | extract what you know, sensing variables, gleaning dependencies |

## Trust in a refactoring tool

Addition (not in the book).

Modern extract tools (rust-analyzer "Extract into function", the TypeScript language service "Extract to method" and "Extract to function") are good but not formally proven. Trust a tool result without a test only when all of these hold:

1. The tool did the whole edit. You typed nothing in the same step.
2. The selection has no macro call, no `eval`, no dynamic property access, no conditional compilation, and no reflection.
3. The build passes with no new warning.
4. The diff shows only the new function and the call. Read it. Check: no line outside the selection changed except the call.

If the tool needs a hand fix (a lifetime, a signature, a `this`), the step is no longer tool-only. Treat it as a manual extraction: run the checklist of "The 3 errors a compiler misses".

## Manual extract method (with tests)

**When:** a method is too long, does several jobs, or holds logic another place needs, and tests exercise it.

**Procedure:**

1. Confirm that tests exercise the code to extract. Check: a deliberate break inside the chunk fails a test. Restore it.
2. Choose the chunk. Disable it (comment it out) but keep it in place.
3. Choose a name. Create the new function with an empty body.
4. Add a call to it at the place of the disabled chunk.
5. Copy the disabled chunk into the new function.
6. Build. Use the errors to find which variables must be parameters and which value must be returned.
7. Change the signature to take those parameters and return that value. If the chunk updated a local accumulator (`total += ...`), return the computed part and let the caller apply it. If more than 1 value passes out, return a tuple or a small struct, or choose a smaller chunk with 1 output.
8. Run the tests. If they fail, compare with the disabled chunk, fix, and run again.
9. When the tests pass, delete the disabled chunk. Check: the diff shows a move and a call, nothing else. Commit as a structure commit.

**Why safe:** the tests check behavior. The disabled chunk is an instant undo. The compiler finds missing variables.

**Limits:** with no tests, this is not safe alone.

**Debt:** none.

Rust hazards:

- A chunk that mutates a local needs `&mut` or must return the new value. Prefer the return value: it keeps the data flow visible.
- A chunk that moves an owned value changes ownership at the call site. Pass `&T` unless the chunk truly consumes it.
- A borrow of `self` held across the chunk can block a `&mut self` method. Extract a free function that takes only the fields it needs, or end the borrow before the call.
- A chunk that returns references into a local of the caller needs a lifetime that ties the output to a parameter: `fn workers<'a>(all: &'a [Slot], skip: &str) -> Vec<&'a Slot>`.
- A chunk that calls a local closure captures what the closure captures. Pass the captured values and rebuild the closure inside, or pass the closure as `impl Fn(&T) -> bool`.

```rust
pub struct Order { pub lines: Vec<(u32, u32)>, pub discount_pct: u32 }

pub fn total_cents(order: &Order) -> u32 {
    let mut total = 0;
    total += lines_total(&order.lines);
    total - total * order.discount_pct / 100
}

fn lines_total(lines: &[(u32, u32)]) -> u32 {
    lines.iter().map(|(qty, cents)| qty * cents).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_applies_discount_after_sum() {
        let o = Order { lines: vec![(2, 500), (1, 1000)], discount_pct: 10 };
        assert_eq!(total_cents(&o), 1800);
    }
}
```

TypeScript hazards:

- Extract to a module function loses `this`. The tool rewrites `this.x` to a parameter, but a hand copy does not, and `this` in a plain function is `undefined` in strict mode.
- A method passed as a callback after extraction (`items.map(this.format)`) loses `this`. Use an arrow function or `.bind(this)`.
- A chunk that names an outer variable compiles even if you meant a parameter: a closure captures it. Check every free name.

```typescript
export class Invoice {
  constructor(private readonly currency: string, private readonly cents: number[]) {}

  lines(): string[] {
    return this.cents.map((c) => this.format(c));
  }

  private format(c: number): string {
    return `${(c / 100).toFixed(2)} ${this.currency}`;
  }
}
```

## The 3 errors a compiler misses

**When:** after each manual extraction with no tests, and after each tool extraction that needed a hand fix.

**Procedure:**

1. Check each variable the extracted code uses. Is it a parameter? If a name in the chunk is also a field or an outer variable, the compiler accepts it and the code now reads the field. If you were about to declare a missing name as a new local in the new function, stop: it is probably a parameter.
2. Check the new name. Does a base type, a trait in scope, or an interface already have a method with that name? If yes, the new method can hide it, override it, or be shadowed by it.
3. Check each parameter and the return value. Find the declaration of each passed variable and confirm the parameter has the same type. Look for implicit conversions.

Check: you wrote 1 line per item for this extraction.

**Why safe:** it targets the errors that no compiler catches. **Limits:** the list covers the common errors, not every error. **Debt:** none.

By language:

- Rust: error 1 is rare (a field needs `self.`), but a local can shadow another with `let`. Error 2 is an inherent method against a trait method of the same name. Error 3 hides in `as` casts and integer literal inference.
- TypeScript: error 1 is real for closures and module variables. Error 3 is real with `any`, loose types and `this`.
- No classes: error 1 is real for globals. Error 3 is real for integer promotion and pointer types in C.

## Tool-only pass (no tests)

**When:** a long method has no tests, and a tool that you trust for this code (see "Trust in a refactoring tool") can extract.

**Procedure:**

1. Make every change with the tool only. Type no other edit in the source.
2. Do not reorder statements. Do not split expressions. Do not rename by hand. No tool checks these.
3. Rename only with the tool's rename.
4. Extract with 2 goals: separate logic from awkward dependencies (I/O, display, globals), and make seams for tests.
5. Extract the conditions, the output calls and the filter logic into named methods. Awkward names are fine for now.
6. Use the new seams to write tests (for example a test double for the output method that records what it gets).
7. Only with tests in place, do the hand edits: reorder, rename, move to a better type.

Check after each tool step: the build passes, and the diff matches the 4 trust checks.

**Why safe:** a good tool refuses an extraction it cannot do safely. All unsafe hand edits wait until tests exist.

**Limits:** statement reordering has no tool check: it is a common bug source. Names after the pass are awkward.

**Debt:** awkward names, and methods that belong to another type. List them.

## Sensing variable

**When:** you must refactor with no tool, and the effect of a code path is only on a local, so a test cannot see it.

**Procedure:**

1. Pick the condition or block to extract.
2. Add a field the test can read, for example `sensed_rush: bool`.
3. Set it inside the block.
4. Write a test whose input enters the block. Assert the field is set.
5. Write a test whose input does not enter the block. Assert the field is not set.
6. Extract the block (manual extract method).
7. Run the 2 tests. Check: both pass.
8. Keep the field and its tests for the whole session. They let you undo and redo an extraction.
9. At the end, delete the field. Delete its tests, or rewrite them to test the extracted method directly. Check: a text search for the field name finds nothing.
10. For deep nesting, repeat: extract a condition, sense inside the extracted method, extract its body.

**Why safe:** the field proves the path still runs after the extraction. It does not prove every detail. Choose how much to test with `characterization-tests`.

**Limits:** it adds temporary production code. Reaching a deep block with a crafted input can be hard.

**Debt:** the field and its tests until step 9. A sensing field left behind is clutter that real code can start to read.

If many locals need sensing, do not make them fields of the original type: other methods then see confusing state. Use a method object.

Rust: a `#[cfg(test)]` field needs `#[cfg(test)]` on every assignment too. It costs nothing in production.

```rust
pub struct Dispatcher {
    pub queue: Vec<u32>,
    #[cfg(test)]
    sensed_rush: bool,
}

impl Dispatcher {
    pub fn new() -> Self {
        Dispatcher {
            queue: Vec::new(),
            #[cfg(test)]
            sensed_rush: false,
        }
    }

    pub fn accept(&mut self, id: u32, priority: u8) {
        if priority > 7 {
            #[cfg(test)]
            {
                self.sensed_rush = true;
            }
            self.queue.insert(0, id);
        } else {
            self.queue.push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_priority_takes_rush_path() {
        let mut d = Dispatcher::new();
        d.accept(1, 9);
        assert!(d.sensed_rush);
    }

    #[test]
    fn low_priority_skips_rush_path() {
        let mut d = Dispatcher::new();
        d.accept(1, 2);
        assert!(!d.sensed_rush);
    }
}
```

TypeScript: a public field that the test reads. Delete it at the end of the session. With no classes: a module flag that the test resets before each run.

## Extract what you know

**When:** a long method has no tests and no trusted tool, and you need a first safe foothold.

**Procedure:**

1. Find a chunk of 2 to 5 lines that you can name easily.
2. Count its coupling: values that pass in plus values that pass out. Fields do not count: they move with the code. A `&mut` parameter (Rust) counts as in and out. Count the locals that a closure in the chunk captures, in Rust and in TypeScript.
3. Prefer the lowest count. 0 is safest: no signature to get wrong.
4. For each value that passes in, find its declaration and confirm its type before you write the signature.
5. Extract it (manual extract method, or the tool).
6. If the count is above 0, add a sensing variable to prove the extraction.
7. Write a few tests for the extracted method.
8. Repeat. Progress is slow at first, then the structure appears.
9. In a bulleted method, do not trust the visible chunks. Look for low-count pieces inside and across them.

Check: each extraction has its coupling count in your notes, and the 3-error checklist passed.

**Why safe:** a low count means few places for a parameter or type error.

**Limits:** "small" means 2 to 5 lines. This size is a temporary foothold in legacy code that has no tests yet, not a general function-length target; for function shape, follow `code-standard` rule 4. A 0-count method that writes global state is safe to extract, but it hides the global write behind a name.

**Debt:** a hidden global write, if any. Record it.

## Gleaning dependencies

**When:** a long method mixes critical logic with secondary logic (logging, metrics, display), an error in the secondary logic is visible at once, and an error in the critical logic is hidden and costly.

**Procedure:**

1. Name the critical behavior.
2. Write tests for the critical behavior only. Cover the conditions that decide it.
3. Extract the secondary code with no tests for it.
4. Run the critical tests after each extraction.

Check: the critical tests fail on a deliberate break of the critical logic.

**Why safe:** the critical behavior has tests. Secondary errors are obvious.

**Limits:** some behavior is left unprotected on purpose. Use it only when the secondary behavior is cheap to break and easy to see. Log text that a user or a parser reads is not secondary.

**Debt:** the secondary code has no tests. List it.

## Method object

**When:** a long method has locals that would be good sensing variables, but fields on the original type would confuse its other methods.

**Procedure:**

1. Make a new type whose only job is to run the long method.
2. Make the method's parameters the new type's constructor parameters. If the method uses fields of the original object, pass the original object too.
3. Move the body into a method `run` on the new type.
4. Make the original method create the new object and call `run`. Check: the original signature did not change, and all tests pass. Commit.
5. Turn locals of `run` into fields, 1 at a time, where you need to sense them.
6. Write tests that create the object, call `run` and read the fields.
7. Break `run` down with the other techniques of this file. The fields are real state of the new type, so these tests can stay.

**Why safe:** the original signature stays. The new fields are visible only to the long method and its parts.

**Limits:** a large move. It adds a type that exists only for structure. The full procedure for doing it with no tests belongs to `seams-and-dependency-breaking`.

**Debt:** a structure-only type. If no domain name appears for it later, inline it when the method is small again.

Rust: owned values in the struct are simpler than borrows. Borrow the original object with a lifetime when you must.

```rust
pub struct Ledger { pub balance: i64 }

pub struct Settle<'a> {
    ledger: &'a mut Ledger,
    entries: Vec<i64>,
    pub rejected: usize,
}

impl<'a> Settle<'a> {
    pub fn new(ledger: &'a mut Ledger, entries: Vec<i64>) -> Self {
        Settle { ledger, entries, rejected: 0 }
    }

    pub fn run(&mut self) {
        for e in std::mem::take(&mut self.entries) {
            if self.ledger.balance + e < 0 {
                self.rejected += 1;
            } else {
                self.ledger.balance += e;
            }
        }
    }
}

impl Ledger {
    pub fn settle(&mut self, entries: Vec<i64>) -> usize {
        let mut job = Settle::new(self, entries);
        job.run();
        job.rejected
    }
}
```

TypeScript: a class with a constructor and `run()`. No classes: a record that holds the parameters and the locals, and functions that take it.

## Strategy rules

1. **Skeletonize** when the control structure will change: extract each condition into 1 method and each body into another, until the method holds only control flow and calls.
2. **Find sequences** when a flat order of steps would clarify: extract each condition with its body into 1 method, until the method is a list of calls. Read the list for the overall sequence and for repeats. It hides the control structure, so go back to skeletonize when that must change.
3. **Extract to the current type first.** When a chunk looks like it belongs to another type (its best name holds the name of a variable it uses, like `reprice_order` using `order`), extract it to the current type with an awkward name. Move it later, when the direction is clear. A move between `impl` blocks or classes later lets the compiler find call sites.
4. **Extract small pieces first.** Large chunks miss details, and the details make the code work. After several small extractions, read the method again for a hidden sequence.
5. **Be ready to redo.** If an earlier extraction blocks a better shape, inline it and extract again. rust-analyzer has an "inline function" assist. TypeScript has "inline variable", and limited function inline: inline by hand under tests.

Each rule uses the extraction procedures above. **Why safe:** each step is 1 extraction with its own check. **Limits:** skeletonize can hide a simple sequence behind tiny methods, so move between rules 1 and 2. **Debt:** awkward names and misplaced methods: list them for a later move.

## Signals that a long method gets better

Addition (not in the book). See `cutover-and-cleanup.md`.

- Fewer lines and a lower maximum nesting depth.
- More extracted methods with tests.
- Lower coupling counts on the remaining chunks.
