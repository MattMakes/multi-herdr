# Sprout and wrap: add new code next to old code

These 4 techniques put new behavior in new, tested code and touch the old code at 1 line or 1 name. Use them when the area cannot go under test now, or when the new work is a separate job. (WELC ch 6)

They test the new code. They do not test the line that calls it. Close that gap with the section "Close the call-site gap" at the end of this file.

## The entry gate

**When:** a change is due, the area has no tests, and you want to edit in place.

**Procedure:**

1. Try to construct the type or call the function in a test. Limit the attempt to about 30 minutes of work. Check: a test that constructs it compiles and runs, or you can name the blocker (a heavy constructor, I/O on import, a global).
2. If it fails, try the `seams-and-dependency-breaking` skill for the blocker. Check: the test runs, or that skill says the break costs too much now.
3. If the break costs too much now, ask: can the change be fresh code with its own interface, at 1 place? Check: you can write its signature.
4. If yes, choose a technique with the table at the end of this file. If no, the change must go inside the old code, and it needs tests first. Go back to step 2.

**Why safe:** the gate tries the full-test path first. The 4 techniques are the fall-back, not the default.

**Limits:** "hack it in now and test it later" almost never gets its "later". Do not take that path.

**Debt:** each sprout or wrap leaves an untested call site. Record it in the output artifact of the skill.

What "construct in a test" means by language:

- Rust: build the struct in a `#[cfg(test)]` module or in an integration test. A struct with private fields and no light constructor is the usual blocker.
- TypeScript: `new X(...)` or a call to the function in a test file. A module that does I/O when it is imported is the usual blocker.
- No classes: call the function with the inputs it needs. Global state and direct I/O are the usual blockers.

## Sprout method

**When:** the new behavior is 1 sequence of statements at 1 place in an existing function, and the type can be built in a test, or the sprout can take its inputs as arguments.

**Procedure:**

1. Find the exact line in the source function where the new behavior must run. Check: you can point to 1 line.
2. Confirm that the new behavior is 1 block at that 1 place. If it is not, stop: this technique does not fit.
3. Write the call to the new function at that line, and disable it (comment it out). Check: the call reads well in context.
4. List the locals of the source function that the new code needs. Make them the arguments. Check: each argument has the declared type of its local.
5. Decide if the sprout returns a value. If it does, assign the result to a local at the call site.
6. Write the sprout test first with the `tdd` skill. The tests call the sprout directly. Check: each test failed once before the sprout had a body.
7. Enable the call. Build. Run all tests. Check: all pass.
8. If the owner type cannot be built in a test, make the sprout a free function (or a static method) that takes the fields it needs as arguments. Check: the sprout test does not construct the owner.

**Why safe:** the old body changes by 1 call line and maybe 1 local. All new logic has tests. The arguments show every value that crosses into the new code, so a diff review can check the call.

**Limits:** the source function stays untested. The call site is untested: a call at the wrong line, with the wrong argument or in the wrong order, passes every sprout test.

**Debt:** an untested call site. A free-function sprout is a staging area: when 2 or more sprouts take the same arguments, they want to become a new type (sprout class).

Pseudo-code:

```text
receive(shipment):
    accepted = reject_damaged(shipment.items)   # sprout, tested alone
    for item in accepted: stock.add(item)
```

Rust. The sprout is a free function in the same module. A `#[cfg(test)] mod tests` in that module can call it without `pub`.

```rust
pub struct Item { pub sku: String, pub damaged: bool }
pub struct Stock { items: Vec<Item> }

impl Stock {
    pub fn receive(&mut self, items: Vec<Item>) {
        let accepted = reject_damaged(items);
        self.items.extend(accepted);
    }
}

fn reject_damaged(items: Vec<Item>) -> Vec<Item> {
    items.into_iter().filter(|i| !i.damaged).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_items_are_dropped() {
        let items = vec![
            Item { sku: "a".into(), damaged: false },
            Item { sku: "b".into(), damaged: true },
        ];
        let kept: Vec<String> = reject_damaged(items).into_iter().map(|i| i.sku).collect();
        assert_eq!(kept, vec!["a".to_string()]);
    }
}
```

TypeScript. An exported module function avoids the class constructor.

```typescript
export interface Item { sku: string; damaged: boolean }

export function rejectDamaged(items: Item[]): Item[] {
  return items.filter((i) => !i.damaged);
}

export class Stock {
  private items: Item[] = [];
  constructor(private readonly db: { save(items: Item[]): void }) {}

  receive(items: Item[]): void {
    const accepted = rejectDamaged(items);
    this.items.push(...accepted);
    this.db.save(this.items);
  }
}
```

## Sprout class

**When:** the new behavior is 1 block at 1 place, and the source type cannot be built in a test in reasonable time. Or the new code is a new job that does not belong to the source type.

**Procedure:**

1. Find the exact line where the new behavior must run, and confirm it is 1 block at 1 place.
2. Name a type that does this job. Try to fit it into a concept the code has already (a shared trait or interface). Check: the name says what the type does, not where it is called.
3. At the change line, write the code that creates the new type and calls it. Disable those lines.
4. List the locals that the new type needs. Make them constructor arguments or method arguments.
5. If the new type returns values, give it a method that returns them, and receive them in the source function.
6. Write the new type test first with the `tdd` skill. Check: its tests do not construct the source type.
7. Enable the lines. Build. Run all tests.

**Why safe:** the source type gets a few new lines only. All new logic is in a type that compiles and runs in a test without the dependencies of the source type.

**Limits:** work moves out of the place where a reader expects it. A small new type can look odd at first. Its value often shows later, when a similar change comes nearby. The call site is untested.

**Debt:** an untested call site. One more type to name and keep.

By language: in Rust, a new struct in a new module, plus a `use` and 2 lines in the source module. In TypeScript, a new class or a module with a factory function. Structural typing lets an old class match a new interface without `implements`. With no classes, a new module with a data record and functions.

## Wrap method

**When:** new behavior must run each time an existing function runs, fully before or fully after its present work. Use it to avoid temporal coupling: 2 jobs in 1 function only because they run at the same time.

**Procedure, form 1 (same name, every caller gets the new behavior):**

1. Find the function. Confirm that the new behavior runs fully before or fully after the old work. If it must run in the middle, use sprout.
2. Rename the old function to a new name and make it private. Copy the parameter list exactly. Do not retype it. Check: the build fails only where the old name is called.
3. Add a new function with the old name and the old signature that calls the renamed function. Check: the build passes and all tests pass. Commit this as a structure commit.
4. Write the new behavior as its own function with the `tdd` skill.
5. Call it from the new function, before or after the call to the old one. Check: all tests pass. Commit this as a behavior commit.

**Procedure, form 2 (new name, only chosen callers get it):**

1. Find the function and confirm the "fully before or after" condition.
2. Write the new behavior as its own function with the `tdd` skill.
3. Add a third function with a new name that calls the new behavior and the old function.
4. Change only the callers that need the new behavior to call the third function. Check: a text search for the old name shows each caller you did not change, and each is meant to stay.

**Why safe:** the old body does not change. In form 1, callers see the same name and signature, and the compiler checks every static call. In form 2, no existing caller changes.

**Limits:** the new behavior cannot run in the middle of the old logic. The renamed function often gets a weak name. Fix that later with extract method, under tests. Form 1 changes behavior for every caller at once.

**Debt:** a weak name on the renamed function. An untested link between the wrapper and its parts.

Dynamic callers are not checked by any compiler: `obj[name]()`, a string-based dispatch table, a dependency-injection container that binds by name, reflection, a serializer that reads method or field names, a test spy on the method name. Search the whole tree for the name as text, including config, templates and test files, before the rename. Check: each text hit is a static call or is updated.

Rust, form 1:

```rust
pub struct Report { pub lines: Vec<String>, pub audit: Vec<String> }

impl Report {
    pub fn export(&mut self) -> String {
        let out = self.render_lines();
        self.record_export(out.len());
        out
    }

    fn render_lines(&mut self) -> String {
        self.lines.join("\n")
    }

    fn record_export(&mut self, bytes: usize) {
        self.audit.push(format!("exported {bytes} bytes"));
    }
}
```

TypeScript, form 1. Mark the old method `private` so the type checker shows each outside caller.

```typescript
export class Report {
  lines: string[] = [];
  audit: string[] = [];

  export(): string {
    const out = this.renderLines();
    this.recordExport(out.length);
    return out;
  }

  private renderLines(): string {
    return this.lines.join("\n");
  }

  private recordExport(bytes: number): void {
    this.audit.push(`exported ${bytes} bytes`);
  }
}
```

## Wrap class

**When:** new behavior must run around calls to an existing type, and you will not add it to that type. Require 1 of 2 reasons: the new behavior is independent and low-level (logging, metrics, retry, cache), or the type is so large that any addition makes it worse.

**Procedure:**

1. Find the call where the change is needed. Confirm the new behavior runs fully before or after the old call.
2. Make a new type that holds the old object.
3. If the old type cannot be built in a test, extract an interface or trait from it first with the `seams-and-dependency-breaking` skill, and make the wrapper hold that interface. Check: a test builds the wrapper around a fake.
4. Write the new behavior in the wrapper with the `tdd` skill.
5. Write the wrapper method that runs the new behavior and calls the inner object.
6. Create the wrapper at the place where the new behavior must be active. Check: all tests pass.

Choose the shape:

- Decorator shape: the wrapper has the same interface as the inner type, so callers cannot tell. Use it when many callers need the new behavior. Decorators can nest. The chain needs 1 real implementation at the bottom.
- Plain shape: the wrapper has its own interface. Use it when 1 or 2 places need the new behavior.

**Why safe:** the old type does not change. The wrapper is new code with its own tests. In the decorator shape, callers keep the same type.

**Limits:** it costs more than wrap method. Deep chains are hard to follow. A decorator must forward every method that clients call.

**Debt:** one more layer. If the wrapper gains more jobs, it becomes a real concept: name it as one.

The forward hazard by language:

- Rust: a missed required trait method is a compile error. A trait method with a default body is not. If the wrapper does not forward it, the default runs, not the inner method. Forward every default method by hand.
- TypeScript: `implements` makes the type checker demand every method. `extends` brings back the silent hazard: a missed method runs the base version.
- No classes: the wrapper is a function that takes the original function and returns a new one.

Rust, decorator shape. `Box<dyn Store>` works the same as the generic.

```rust
pub trait Store {
    fn put(&mut self, key: &str, value: String);
    fn get(&self, key: &str) -> Option<String>;
    fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
}

pub struct CountingStore<S: Store> {
    inner: S,
    pub writes: usize,
}

impl<S: Store> CountingStore<S> {
    pub fn new(inner: S) -> Self {
        CountingStore { inner, writes: 0 }
    }
}

impl<S: Store> Store for CountingStore<S> {
    fn put(&mut self, key: &str, value: String) {
        self.writes += 1;
        self.inner.put(key, value);
    }
    fn get(&self, key: &str) -> Option<String> {
        self.inner.get(key)
    }
    fn contains(&self, key: &str) -> bool {
        self.inner.contains(key)
    }
}
```

TypeScript, decorator shape:

```typescript
export interface Store {
  put(key: string, value: string): void;
  get(key: string): string | undefined;
}

export class CountingStore implements Store {
  writes = 0;
  constructor(private readonly inner: Store) {}

  put(key: string, value: string): void {
    this.writes += 1;
    this.inner.put(key, value);
  }

  get(key: string): string | undefined {
    return this.inner.get(key);
  }
}
```

## Async, locks and threads

Addition (not in the book).

- A wrap around an `async` function must await the inner call before an "after" step. Otherwise the step runs before the work ends. In TypeScript, a missed `await` compiles. Turn on a lint for floating promises if the project has one.
- Cancellation: in Rust, a future dropped at an `.await` point skips the "after" step. If the after step must always run (release, audit), put it in a guard type whose `Drop` runs it, or document that it can be skipped.
- A wrapper that takes a lock and calls an inner object that takes the same lock deadlocks with a non-reentrant lock. Read the inner code for its locks before you add one around it.
- A sprout called inside a held lock runs inside that lock. Keep the sprout free of I/O and of calls back into the owner.
- Order of side effects: an "after" step now runs after the inner side effects. If a reader of those effects (another thread, a subscriber) can observe the gap, pin the order with a test.

## Choose the technique

| Question | Answer | Use |
|---|---|---|
| Can the change area run in a test now? | yes | none of these: test in place, then change (see `tdd-on-legacy.md`) |
| Is the new work 1 block at 1 place? | no | none of these: get tests in place first |
| Can the source type compile and be built in a test? | yes | sprout method or wrap method |
| | no | sprout class or wrap class |
| Does the new work run in the middle of the old logic? | yes | sprout |
| Does it run fully before or after, and matter as much as the old work? | yes | wrap |
| Does every caller need it? | yes | wrap method form 1, or wrap class in decorator shape |
| Do only 1 or 2 callers need it? | yes | wrap method form 2, or wrap class in plain shape |

When the existing function reads as a clear algorithm, sprout keeps it clear. When the new behavior is as important as the old work, wrap, and let the wrapper become the new top-level algorithm.

## Close the call-site gap

Addition (not in the book).

A sprout or a wrap leaves 1 untested link: the call. Close it with 1 of these, best first. Check: the deliberate break in each item fails a test.

1. **A characterization test through the source function.** If the source function can run in a test, even with fakes, write 1 test that drives the input which reaches the new code and asserts the effect at the output. Break the call (comment it out) and confirm that this test fails. Restore it.
2. **A test of the wrapper composition.** For wrap method and wrap class, test the wrapper with a fake inner object that records calls. Assert the new behavior and the inner call happen, in the right order. Break the order and confirm the test fails.
3. **A differential run.** Run the old build and the new build on the same recorded inputs and compare the outputs. The only expected difference is the new behavior. See `differential-runs.md`.
4. **A reviewed call site.** If none of these is possible now, record the call site as untested in the output artifact, with file, line, the values passed and why no test exists. Read the diff of that line against the arguments list of step 4 of the procedure before the commit.

A sprout or a wrap with no item from this list is not done.
