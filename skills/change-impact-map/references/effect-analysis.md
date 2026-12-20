# Effect analysis

How to find every effect of a change and write it down. Read this file at procedure steps 4 and 5, and whenever an effect list feels short.

An **effect** is a value or an action outside the change point that the change can alter. Domain knowledge is not necessary to find effects. You follow what writes what and what reads what (WELC ch 11).

## 1. Reason backward: what can change a result (WELC ch 11)

**When to use it.** To learn which state can change the results of a unit after it is created. It is also the direction of a bug hunt: from a wrong value back to its source.

**Procedure.**

1. Pick the unit: a type, a module, or a set of functions that share data.
2. For each function that returns a value, list each field and each outside thing it reads. Check: every read in the body is on the list.
3. For each field, ask: can anything change it after construction? Look for these 3 cases:
   - The field holds a reference that the caller also holds (an alias).
   - The field is a collection whose items can change.
   - The field type has a method that changes its own state.
4. Follow each alias to where it is created and filled. Check whether all writes happen before the unit is created. Check: you can name the last write.
5. Write the result: "after creation, results can change only through X and Y", or "nothing can change them".
6. Where you prove that nothing changes a field, note it in the map as a candidate to mark constant. Do it later, as a separate structure commit.

**Why it is safe.** It reads only.

**Limits.** It needs every writer. A writer in another module, in a trait impl, or behind reflection can escape the search. Use the firewall check in section 6.

**Debt it leaves.** None.

## 2. Reason forward from the change points (WELC ch 11)

**When to use it.** Before the change, to find where tests must go. It is the main direction of this skill.

**Procedure.**

1. List every change point. Include the place you remove behavior from and the place you add behavior to.
2. For the first change point, find its callers inside the unit. Note if only outside code calls it.
3. Write what it modifies: fields, collections, new values it creates and stores, outside resources. Write each one as an arrow in the effect sketch (section 4).
4. For each modified thing, find every reader. Add an arrow to each reader.
5. Skip a reader whose result does not depend on the modified state. Write the reason.
6. Repeat steps 2 to 5 for each other change point. Reuse the parts already in the sketch.
7. Include the helper types that the change creates or fills. Check their functions for further effects.
8. Include every other implementation that shares the data: subclasses and superclasses, other impls of the same trait, other objects of the same structural type.
9. Find every client of the unit. A missed client is the most common error. Use `use-case-inventory.md` for the search.
10. Mark the readers at the edge of the sketch that a test can call. These are candidate test points. Choose among them with `pinch-points.md`.

Check for the whole procedure: each arrow in the sketch has a reader at its end, or the word "exit" and the channel name.

**Why it is safe.** It reads and writes notes only.

**Limits.** Steps 8 and 9 depend on a complete search. A search can miss a dynamic caller. List each search you ran in the map, so a reviewer can see what was not searched.

**Debt it leaves.** None.

## 3. The repeatable search loop (WELC ch 11)

Use this loop as the mechanical form of section 2.

1. Take a function that will change.
2. If it returns a value, read each caller. Check: you ran a references search and read each result.
3. If it modifies values, find each function that reads them. Then find each function that calls those functions. Repeat until the chain reaches a test point or an exit.
4. Find each other implementation that uses the same fields and functions.
   - Rust: every impl of each trait that the type implements, every blanket impl, every generic function bound by the trait, and each trait default method that calls a changed required method.
   - TypeScript: every `extends` subclass, every object of the same structural type, and every prototype patch.
   - A language with no classes: every function that reads the same global or struct.
5. Read the parameters of the changed functions. Check whether the changed code uses the parameters, or values their functions return.
6. Find each global or static value that any function on the list modifies.

**Stop rule for the loop.** Stop a chain at a firewall (section 6), at a test point, or at an exit channel (section 5). Stop the loop when a full pass adds no new arrow.

## 4. The effect sketch as text (WELC ch 11)

**When to use it.** When the effects are too many to hold in memory. It is the core of the map artifact.

**Procedure.**

1. Write 1 line for each arrow, in the form `source -> target  [channel]`.
2. A source or a target is a variable, a field, a function result, or an exit. Write a function as `name()`.
3. Start with the change points. Write them as `change: <what changes>`.
4. Do not group by type or by object. Follow the data.
5. Build a small sketch for each change point. Then join them and remove duplicate lines.
6. Mark each end with no outgoing arrow inside the area. Write `exit` and the channel, or `test point`. These are where effects leave the area.

Example of the format:

```text
change: retry_limit (3 -> 5)
retry_limit -> send_with_retry()             [return value]
send_with_retry() -> Delivery.attempts       [parameter mutated]
send_with_retry() -> METRICS.retries         [global write]
METRICS.retries -> health_report()           [global read]
send_with_retry() -> exit                    [network: up to 5 requests]
send_with_retry() -> exit                    [time: up to 5 waits]
health_report() -> test point
```

Check: each change point is the source of at least 1 line, and each line ends at an exit or reaches a test point through other lines.

**Why it is safe.** It is a note.

**Limits.** The sketch is only as complete as the searches behind it. There is no proof that it is complete. Section 8 and the stop rule of `SKILL.md` give a practical limit.

**Debt it leaves.** None.

### Simplify the sketch by removing duplication (WELC ch 11)

When 2 functions read the same data directly, check whether 1 can call the other. After that change, a test of the outer function also runs the inner one, and the sketch has fewer ends. This is a code change. Do not do it inside the map. Record it as a candidate for `safe-swap`, after tests exist. Its limit: the inner function still needs its own test if other callers use it directly.

### Effects and encapsulation (WELC ch 11)

A dependency break can add a path to the sketch: a new constructor parameter, a wider visibility, a new setter. When `seams-and-dependency-breaking` adds such a path, add it to the sketch. When test coverage and encapsulation conflict, choose coverage. Restore the encapsulation later under the tests. The new path is debt: record it in "Open risks".

## 5. Channels: where an effect can go

The book names the first 3 channels and language extras (WELC ch 11). The others are an addition.

Write each channel in the map. Give it an entry, or "none" with a reason.

| # | Channel | What to look for |
|---|---|---|
| 1 | Return values | each caller that uses the value. A caller that ignores it stops the chain. |
| 2 | Parameters mutated or called | objects, buffers or collections passed in and changed. The caller reads them later. A callback or closure passed in and called: a change in when, how often or with what it is called is an effect. |
| 3 | Global and static data | statics, singletons, module state, caches, registries. No signature shows this channel. |
| 4 | Language extras | macros, decorators, proxies, getters and setters, destructors, operator overloads, trait impls in other packages. |

Addition (not in the book). The channels below come from practice. The book does not list them.

| # | Channel | What to look for |
|---|---|---|
| 5 | Files | paths written or read, file names, formats, permissions, temp files that stay. |
| 6 | Databases | tables, columns, queries, migrations, transaction scope, row order. |
| 7 | Network | requests, their count, order, headers, retries, timeouts. |
| 8 | Environment | environment variables, the current directory, process arguments, config files. |
| 9 | stdout and stderr | text, line order, encoding, whether output is a terminal. Another program can parse it. |
| 10 | Exit codes | each code and each path to it. Scripts and CI depend on them. |
| 11 | Logs and telemetry | event names, fields, levels, metric names. Dashboards and alerts read them. |
| 12 | Errors and panics | error types, messages, which call fails, whether a failure becomes a panic or an exception. |
| 13 | Time | clocks read, timeouts, sleeps, dates in output, time zones. |
| 14 | Randomness | seeds, random choices, hash map order, unique ids. |
| 15 | Order of side effects | which write happens first, and what a reader sees if the process stops between 2 writes. |
| 16 | Concurrency and timing | threads, async tasks, channels, locks, shared memory. A change in timing can change which task wins. |
| 17 | Performance | run time, memory, the number of calls to a slow resource. |
| 18 | Serialized formats | a JSON shape, a schema, a wire format, a config format that another process or an older version reads. See `use-case-inventory.md`, section 4. |

**How to search each added channel.** Search the change points and every function on the sketch for the calls that reach the channel. Search for the names below with a text search, then read each hit.

- Files: `open`, `write`, `read`, `create_dir`, `remove`, `rename`, `fs.`, `path`.
- Databases: `query`, `execute`, `transaction`, SQL keywords, ORM model names.
- Network: `fetch`, `request`, `connect`, `socket`, HTTP client names.
- Environment: `env::var`, `process.env`, `current_dir`, `cwd`, `args`.
- stdout and stderr: `print`, `println!`, `eprintln!`, `console.`, `write!` to a stream.
- Exit codes: `exit`, `process.exit`, the return value of `main`.
- Logs: the names of the log and metric functions of the project.
- Errors: `?`, `throw`, `panic!`, `unwrap`, `expect`, `catch`, `Result`, `reject`.
- Time: `now`, `Instant`, `SystemTime`, `Date`, `setTimeout`, `sleep`.
- Randomness: `rand`, `random`, `Math.random`, `uuid`, hash map iteration.
- Concurrency: `spawn`, `thread`, `async`, `await`, `Promise.all`, `Mutex`, `channel`, `Atomic`.

**Concurrency.** For each shared value on the sketch, write who writes it, who reads it, and what orders them: a lock, a channel, a join, or nothing. A change that adds an `await`, moves a lock, or splits 1 write into 2 changes what another task can see. Write that as an effect on channel 16, even when the result is the same in a single-thread test. Record it in "Open risks" if no test can sense it.

**Performance.** Write a performance effect when the change alters the number of loops, calls to a slow resource, allocations in a hot path, or the size of a data structure. A characterization test does not pin performance. Record the measure to take (a benchmark, a call count, a timing) in the map. If no measure exists, put the effect in "Open risks".

## 6. Firewalls: where an effect cannot pass (WELC ch 11)

**When to use it.** To stop a search at a point where the language guarantees that an effect cannot pass. Also to find where a guarantee is weaker than it looks.

**Procedure.**

1. List the firewalls of the language (below).
2. At each firewall, stop the search. A private field can be read only by code of its own type or module.
3. Where a firewall is missing (a field with a wide scope), extend the search to all code in that scope and to all other implementations.
4. To prove that no outside code uses a field, make it private and compile. Revert the probe unless you keep it as a separate structure commit. Check: the diff is empty after the revert.
5. Check each escape hatch of the firewall. Do not trust a keyword without that check.

**Why it is safe.** Steps 1 to 3 and 5 read. Step 4 is a compile probe that you revert.

**Limits.** Reflection, unsafe code and casts defeat most firewalls.

**Debt it leaves.** None.

### Rust firewalls and escape hatches

Firewalls:

- Module privacy: a private item is visible in its module and its child modules only. `pub(crate)` and `pub(super)` limit the scope.
- Ownership: a value owned by a field cannot change through an outside alias.
- A shared borrow `&T` and a binding without `mut` forbid a change of the value itself.

Escape hatches:

- Interior mutability: `Cell`, `RefCell`, `Mutex`, `RwLock`, `OnceCell`, atomics, `UnsafeCell`. A `&self` function can change state through them.
- Shared ownership: `Rc<RefCell<T>>` and `Arc<Mutex<T>>` give many owners 1 mutable value.
- `unsafe` blocks, `static mut`, and raw pointers.
- Process state: environment variables, the current directory, `thread_local!`.

Example: the signature takes `&self`, and the function still changes state.

```rust
use std::cell::Cell;

pub struct Counter {
    hits: Cell<u32>,
}

impl Counter {
    pub fn new() -> Self {
        Counter { hits: Cell::new(0) }
    }

    pub fn peek(&self) -> u32 {
        self.hits.set(self.hits.get() + 1);
        self.hits.get()
    }
}
```

A search for `&mut self` misses `peek`. Search for the escape-hatch type names in each type on the sketch.

### TypeScript firewalls and escape hatches

Firewalls:

- `#private` fields: the runtime enforces them.
- Closures: a variable inside a function body is not visible outside.
- Module scope: a name that is not exported is not importable.

Escape hatches:

- `private`, `protected` and `readonly` are compile-time only. `as any` and bracket access pass them.
- `readonly` and `Object.freeze` are shallow. The inner objects stay mutable.
- An object or array passed to a function is shared by reference. Both sides see a change.
- `Object.defineProperty`, prototype patches, getters and setters, and `Proxy` add hidden code.

Example: `readonly` does not stop a change through an alias.

```ts
interface Settings {
  readonly tags: string[];
}

export function makeSettings(tags: string[]): Settings {
  return { tags };
}

export function aliasDemo(): number {
  const source = ["a"];
  const settings = makeSettings(source);
  source.push("b");
  return settings.tags.length;
}
```

`aliasDemo` returns 2. The caller still holds `source`, so the "read-only" settings change.

### Language with no classes

- A `static` at file scope (C) limits a global to 1 file.
- `const` on a pointer target can be cast away.
- Every pointer to a struct is an alias.

## 7. Project rules that shorten the search (WELC ch 11)

**When to use it.** When the same kind of check never finds anything in this code base.

**Procedure.**

1. Notice when you stop checking for a kind of effect, because the code base never does it.
2. To find such a rule on purpose, imagine a way 1 part of the code could affect another that you have not seen here. If the answer is "nobody here would do that", you found a rule.
3. Write the rule in the map under "Searches run": for example, "a list passed to a constructor is never changed after the call".
4. Check the rule 1 time with a search before you rely on it. Check: the search and its result are in the map.
5. Use the rule to skip that check in the rest of the map.

**Why it is safe.** It reads only. Step 4 is the protection.

**Limits.** In poor code, the rules are unknown or have exceptions. A false rule hides effects. If the step 4 search finds 1 exception, drop the rule.

**Debt it leaves.** None.

Rust and functional languages enforce many such rules in the type system. In TypeScript they are conventions only. A lint rule can enforce some.

## 8. When the effect list is complete enough

Addition (not in the book). Use this check before you leave step 4 of the procedure.

1. Each channel of section 5 has an entry or "none" with a reason. Check: 18 rows in the map.
2. Each change point has a list of callers, with the search that found them.
3. Each arrow ends at an exit, a firewall or a test point.
4. Each place you could not search is in "Open risks".
