# Large class: find responsibilities and extract classes

A large class (in Rust, a large `impl` block or module; with no classes, a large file of functions on 1 record) hides several jobs. This file gives the read-only heuristics that find the jobs, then the 2 ways to move a job out. (WELC ch 20)

A responsibility is a reason to change. It is not a method.

## Strategy first

**When:** you found many responsibilities and want to fix them all now.

**Procedure:**

1. Record the responsibilities in the output artifact. Check: each has a name and the methods and fields that belong to it.
2. Extract a class only when the current change touches its responsibility. Check: the extraction serves the change in the task.
3. Do a large burst of extractions only when the task asks for it and accepts a short period of risk, even with tests.
4. After the first extractions, move in a better direction. Do not chase an ideal design drawn on paper.

**Why safe:** spreading the work spreads the risk. Each extraction is protected when it happens.

**Limits:** slow. The record of step 1 must stay current or the plan is lost.

**Debt:** the responsibilities not yet extracted. They are listed, so they are visible.

## Which level to fix first

**When:** a type is too large and you must decide what kind of problem it has.

**Procedure:**

1. Write the main purpose of the type in 1 sentence.
2. Check the implementation level: does the type do all the work itself, or does it delegate to small types? A type that delegates is a facade, and a facade is acceptable.
3. Check the interface level: does the public interface look like several types?
4. Fix the implementation level first: extract types and delegate to them. Callers do not change.
5. Fix the interface level later: give each client group its own interface (see "Client-specific interfaces"), then move code to a front type.

**Why safe:** an implementation-level extraction changes no caller. An interface-level change does change callers, so it needs tests around them first.

**Limits:** "responsibility" is a judgment. Splitting every responsibility can be too much: a type that only wraps a map does not need 3 more types.

**Debt:** an interface that is still too wide, until step 5 runs.

## The heuristics (read-only)

None of these edits code. Each gives candidates. Run them in order until the jobs are clear.

For all 7: **when** you cannot see the jobs of a large type. **Why safe:** read-only, except heuristic 3, whose extractions follow `long-method.md`. **Limits:** method names do not show the lower levels of work, and each heuristic finds candidates, not decisions. Check each candidate: you can name its responsibility in 1 sentence before you extract it. **Debt:** none.

### 1. Group the methods

1. List every method with its access level. In Rust, include the methods of every `impl` block for the type, trait impls too. In TypeScript, include `#private` members.
2. Group methods by name and purpose. For each, ask: why is it here, what does it do for the type?
3. Do not force each method into a group. Look for groups off to the side of the main purpose.
4. Record the groups. Do not extract now.

Check: the record lists each group with its methods.

### 2. Look at hidden methods

1. Count the private methods.
2. If there are many, look for a group that would be the natural public interface of another type.
3. That group is a candidate type. The original type would use it privately.

The signal: if you want to test a private method, it wants to be public on another type. Do not reach a private member from a test with a cast in TypeScript: that hides the signal. Rust lets a child test module call a private `fn`, so the urge is weaker, but the signal is the same.

### 3. Look for decisions that can change

1. Read for decisions made in the code: a fixed database, a fixed API, a fixed format.
2. For each, extract a method named after the information it gets, not after the call it makes (`current_rates()`, not `http_get_rates()`). Use `long-method.md` for the extraction.
3. Group the methods again. If a set now hides 1 resource, it is a candidate type: in Rust a trait with 1 real impl, in TypeScript an injected interface.

Check: each fixed decision is behind 1 named method.

### 4. Draw a feature sketch

1. Draw a node for each field.
2. Draw a node for each method. Skip constructors: they touch every field.
3. Draw an arrow from each method to each field and method it uses.
4. Look for clusters: many arrows inside, few out.
5. Look for pinch points: a few arrows that join 2 large clusters. A pinch point is a good place for a type boundary and for tests.
6. Circle each candidate cluster. The arrows that cross the circle are the interface of the new type. Name it.
7. Try the reverse split too: extract the other cluster. Pick the one with the cleaner interface and name.
8. If a method needs 1 value from the other cluster, pass the computed value across. Do not pass a reference back.
9. Throw the sketch away after use.

Check: each candidate has a name and an interface list.

A feature sketch is not an effect sketch. Its arrows point to what a method uses. An effect sketch (from `change-impact-map`) points to what a change affects. Do not mix them in 1 drawing.

As an agent, draw the sketch as a text list. Build it with a search per field name inside the type:

```text
field rates      <- current_rates, quote, refresh_rates
field cache      <- quote, refresh_rates, clear
field audit_log  <- record, flush
method quote     -> rates, cache, current_rates
method record    -> audit_log
cluster A: rates, cache, current_rates, quote, refresh_rates, clear
cluster B: audit_log, record, flush
crossing arrows: quote -> record (1 arrow): pinch point
```

In Rust, the split often pleases the borrow checker: a method that needed `&mut self` for 1 cluster now borrows only the new struct.

### 5. Find the primary responsibility

1. Write the job of the type in 1 sentence.
2. Add a clause for each thing clients need from it.
3. Find the clause that matters most. That is the primary responsibility.
4. Mark the other clauses as candidates to move out.

### 6. Scratch refactoring

If the jobs are still not clear, refactor freely in a scratch branch or worktree to learn the code. Throw the result away. Do not treat it as a plan: it shows the code, not the design you will build. Check: the scratch branch is deleted and the real branch has no commit from it.

### 7. Focus on the current change

If there are too many jobs to act on, look only at the current change. If it adds a new way to do something, that "something" is a responsibility. Extract it and make it replaceable.

## Client-specific interfaces

**When:** different clients use different subsets of a large type, and every change to it touches all of them.

**Procedure:**

1. Group the methods by the clients that call them. Check: a search for each method name lists its clients.
2. Make 1 interface for each group. Make the large type implement each one. Check: the build passes.
3. Change each client to depend on its interface, not on the large type. Check: the build passes and all tests pass. These 3 steps change no runtime behavior: commit them as a structure commit.
4. Later, add a front type that implements 1 interface and delegates to the large type. Change the clients to create the front. This changes client code, so the clients need tests first.
5. Remove the moved methods from the large type.

**Why safe:** steps 1 to 3 are type changes only. Step 4 is guarded by client tests.

**Limits:** step 4 is harder than it looks. The large type often must expose more so the front can work.

**Debt:** until step 5, 2 ways to reach the same behavior.

By language: Rust, 1 trait per client group, and clients take `&impl JobControl` or `&dyn JobControl`. TypeScript, 1 interface per group, and step 3 is a type annotation change because of structural typing. No classes, 1 header or module per client group.

## Extract class with tests

**When:** you named a responsibility, and the type can run in a test.

**Procedure:**

1. List every field and method that will move.
2. Decide which methods need tests. Test a private method through the public method that calls it. Do not make it public for the test.
3. Write those tests. Check: a deliberate break in each method to move fails a test.
4. Make the new type. Move the fields, then the methods, 1 at a time. The old type holds the new one and forwards calls. Check: build and run all tests after each move. Commit each move as a structure commit.

**Why safe:** tests cover each moved method through a public path. Each move is small and checked.

**Limits:** many large types cannot run in a test. Then use the next section, or `seams-and-dependency-breaking`.

**Debt:** forwarding methods on the old type. Remove each one when its callers move to the new type.

Rust, the end state: the new struct is a field, and the old method forwards.

```rust
pub struct RateTable { rates: Vec<(String, u32)> }

impl RateTable {
    pub fn rate(&self, code: &str) -> Option<u32> {
        self.rates.iter().find(|(c, _)| c == code).map(|(_, r)| *r)
    }
}

pub struct Billing {
    table: RateTable,
    pub audit: Vec<String>,
}

impl Billing {
    pub fn new(rates: Vec<(String, u32)>) -> Self {
        Billing { table: RateTable { rates }, audit: Vec::new() }
    }

    pub fn rate(&self, code: &str) -> Option<u32> {
        self.table.rate(code)
    }

    pub fn charge(&mut self, code: &str, units: u32) -> Option<u32> {
        let total = self.table.rate(code)? * units;
        self.audit.push(format!("{code}:{total}"));
        Some(total)
    }
}
```

## Extract class without tests (the prefix procedure)

**When:** a responsibility must move out now, and tests cannot be written now.

**Procedure:**

1. Pick 1 responsibility to move.
2. Find the fields that must move. Move their declarations to a separate section of the type. Check: the build passes.
3. For each whole method that must move, extract its body into a new method with a unique capital prefix, for example `MOVING_rate`. The old method now only calls the new one. Copy the parameter list exactly. Put the new method in the separate section. Check: the build passes.
4. For each part of a method that must move, extract that part into a new method with the same prefix, in the separate section. Check: the build passes.
5. Search the text of the type and every subtype for each moved field name. Confirm that no code outside the prefixed methods uses it. Do not trust the compiler here: a subtype field with the same name (shadowing) makes the compiler resolve the use to the other field. Check: each text hit is inside a prefixed method.
6. Move the fields and the prefixed methods to the new type. Create an instance of the new type in the old type. Build, and fix each error by a call through that instance. Check: the build passes.
7. Remove the prefix from each moved method. Build, and fix each error by the new name. Check: a text search for the prefix finds nothing. The build passes.
8. Replace the partner of the original procedure with these agent checks: read the full diff before each commit, confirm that each moved line is a move and not an edit, and run all tests that exist.

**Why safe:** the original methods stay where they are. Only their bodies move, so old names and override relations stay. The prefix makes sure a new name cannot clash with or override an existing name. The text search catches the shadowing that the compiler cannot see.

**Limits:** the main risks come from inheritance. A moved method that overrode another makes callers silently call the base version. A moved field that hid a base field makes the hidden one visible. The text search of step 5 can miss a use.

**Debt:** the moved code has no tests. Add them as soon as the new type can run in a harness: it usually can, because it has fewer dependencies.

By language:

- Rust: no inheritance and no field shadowing between types, so the main risk does not apply. The Rust risk is method resolution: an inherent method wins over a trait method of the same name. If a moved method shares a name with a trait method in scope, a call can silently resolve to the other one. The prefix of step 3 prevents this. Local `let` shadowing inside a function is a separate risk: check it in the diff.
- TypeScript: a subclass can redeclare a field, and a method can override without the `override` keyword. Turn on `noImplicitOverride` before you start.
- No classes: the shadowing risk is a local or a macro with the name of a global. Search the text.

## Signals that a large class gets better

Addition (not in the book). See `cutover-and-cleanup.md` for how to measure them over time.

- Fewer methods and fields on the type.
- Fewer methods that touch fields of more than 1 cluster.
- Fewer clients that depend on the whole type instead of an interface.
