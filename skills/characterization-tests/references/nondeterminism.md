# Make the output deterministic

Addition (not in the book). The record loop records a value from 1 run and expects it on every later run. A value that changes from run to run makes the test fail with no change to the code, or makes it pass for a wrong reason. Make the output deterministic before you record anything.

## Inject or scrub

There are 2 ways to make a value stable:

- **Inject.** Change the code so that the test supplies the source of the value: a clock, a random generator, an id generator. The test then knows the exact value and can assert on it. This is a structure change, so it needs a seam. Make it with `seams-and-dependency-breaking`, in its own structure commit.
- **Scrub.** Leave the code as it is. Replace the unstable part of the output with a placeholder before the comparison. See the scrubbers in [golden-master.md](golden-master.md).

Prefer injection when a seam is cheap: it keeps the value checkable. Use a scrub when the seam costs more than the test, or as a first step before the seam exists. A scrub hides a bug inside the scrubbed value, so add a separate test for that value later.

## The sources

| Source | Symptom | Inject | Scrub or stabilize |
|---|---|---|---|
| wall clock, today's date | timestamps differ per run, a test fails at midnight or at a month end | pass a clock (a function or a trait that returns the time) | replace timestamps with `<TIME>` |
| monotonic timers, durations | elapsed times in output or logs | pass a timer, or a fixed duration | replace with `<DURATION>` |
| random numbers | shuffled order, random choices | pass a seeded generator | none: inject |
| UUIDs and other generated ids | new ids per run | pass an id generator that counts | replace with numbered `<UUID-n>` |
| hash map and hash set order | a list built from a map changes order | use an ordered map in the output step, or sort in the test | sort the lines before the comparison |
| file paths | temp directories, home directory, absolute paths | pass the root directory | replace the known root with `<TMP>` |
| environment variables, locale, time zone | different output on another machine | pass the values in, or set them in the test process | set them to fixed values for the test |
| thread and task order | lines from workers interleave differently | run 1 worker in the test, or collect then sort | sort, or compare as a set |
| floating-point formatting | `0.30000000000000004`, platform differences in the last digit | format with a fixed precision in the output step | round to the precision the consumer reads |
| memory addresses, object ids | `0x7ffd...` in debug output | none | replace with `<ADDR>` |
| network and external services | answers differ or time out | pass a fake of the client (see [test-code.md](test-code.md)) | none: inject |
| process ids, host names, user names | differ per machine | pass them in | replace with exact known values |

Notes by language:

- Rust: `HashMap` and `HashSet` use a random seed per process, so their iteration order changes between runs. `BTreeMap` iterates in key order. `{:?}` output of a `HashMap` is unstable.
- TypeScript: `Map`, `Set` and object keys keep insertion order, except that integer-like object keys come first in numeric order. The order is stable if the insertion order is stable. `Date.now()`, `new Date()`, `Math.random()` and `crypto.randomUUID()` are the usual sources. The time zone comes from the process environment (`TZ`).

## Procedure

1. Run the unit twice with the same input and compare the outputs. Check: a diff of the 2 outputs.
2. For each difference, find its source in the table. Check: each differing part has a named source.
3. Look for sources that the 2 runs did not show: search the code under test for clock, random, id, map iteration, environment and thread calls. Check: a list of the calls found.
4. For each source, choose inject or scrub. Write the choice and the reason in the coverage table.
5. Apply the injections as structure commits, with `seams-and-dependency-breaking`. Check: the existing tests pass after each commit.
6. Write the scrubbers. Check: each scrubber changes a sample output only at the unstable part.
7. Run the test 10 times in a row. Check: 10 identical results.

## Examples of injection

Rust. A clock as a function parameter. The production caller passes the real clock, and the test passes a fixed one.

```rust
use std::time::{SystemTime, UNIX_EPOCH};

pub fn system_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn receipt_header(order_id: u32, now_secs: &dyn Fn() -> u64) -> String {
    format!("order {order_id} at {}", now_secs())
}

pub fn receipt_header_now(order_id: u32) -> String {
    receipt_header(order_id, &system_now_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_shows_order_and_epoch_seconds() {
        assert_eq!(receipt_header(7, &|| 1_700_000_000), "order 7 at 1700000000");
    }
}
```

`receipt_header_now` keeps the old signature for the old callers. This is the shape of a parameterized function with a wrapper: callers do not change, and the test reaches the inner function.

Rust. An id generator as a trait, with a counting fake:

```rust
use std::cell::Cell;

pub trait IdSource {
    fn next_id(&self) -> String;
}

pub struct CountingIds(Cell<u32>);

impl IdSource for CountingIds {
    fn next_id(&self) -> String {
        let n = self.0.get() + 1;
        self.0.set(n);
        format!("id-{n}")
    }
}

pub fn new_ticket(title: &str, ids: &dyn IdSource) -> String {
    format!("{}: {title}", ids.next_id())
}
```

TypeScript. Defaults keep the old call sites working:

```typescript
export interface Deps {
  now: () => Date;
  random: () => number;
}

const realDeps: Deps = { now: () => new Date(), random: Math.random };

export function pickWinner(names: string[], deps: Deps = realDeps): string {
  const i = Math.floor(deps.random() * names.length);
  return `${names[i]} won at ${deps.now().toISOString()}`;
}

export const fixedDeps: Deps = {
  now: () => new Date("2024-01-02T03:04:05.000Z"),
  random: () => 0.5,
};
```

## Concurrent and asynchronous code

The order of events across threads, tasks or callbacks is part of the output. Characterize it in 3 layers:

1. **The result when the work completes.** Wait for all work to complete, then record the final state. Sort or compare as a set when the order is not part of the contract. Check: 10 runs give the same final state.
2. **The order guarantees that a caller depends on.** For example "the done event comes after every item event". Assert the guarantee, not the full interleaving. Check: the assertion fails when you delay the done event in a deliberate break.
3. **The interleaving.** Pin it only when a consumer reads it. To pin it, make the schedule deterministic: run on 1 thread, use a test executor that runs tasks in a fixed order, or replace the scheduler with a fake that steps the work by hand.

Rules:

- Never wait with a fixed sleep. Wait for the event or the state, with a timeout that fails the test. A sleep makes the test slow and flaky at the same time.
- Use a fake clock for timers, retries and timeouts. Advance it in the test. In TypeScript, the fake timers of Jest and Vitest do this. In Rust, pass the clock or the sleep function in.
- Record a timeout, a cancellation and a retry as behavior: how many attempts, in which order, and the final error.
- A race that appears only under load is not a characterization target. Report it as a finding. Do not try to pin it.

## Detect a flaky characterization test

A flaky test is a test that passes and fails on the same code. A flaky characterization test is worse than none: it teaches people to ignore red tests.

Procedure:

1. Run each new test 10 times in a row. Check: 10 passes. Use 20 runs when the test touches time, processes, threads or the file system.
   - Rust: `for i in $(seq 10); do cargo test <name> || break; done`
   - TypeScript: `for i in $(seq 10); do npx vitest run <file> || break; done`, or the same loop with `npx jest <file>`.
2. Run the suite in a different order. Check: it passes.
   - Rust runs tests in parallel threads, so the order already varies. Also run with `-- --test-threads=1`: a test that passes only in parallel, or only in series, shares state with another test.
   - Vitest: `--sequence.shuffle`. Jest: `--randomize`.
3. Run the test alone, by its name. Check: it passes alone. A test that passes only after another test depends on that test.
4. If any check fails, find the source. Use the table above. Shared state between tests (a global, a static, an environment variable, the current directory, a file in a fixed path) is the most common source.
5. Fix the source in the test: inject, scrub, use a fresh temp directory per test, reset module state per test. Do not add a retry. Do not widen a tolerance until the test cannot fail.
6. If you cannot make it stable, delete the flaky test and record the behavior as not pinned in the coverage table, with the reason. Then make the planned change smaller, as the stop rule says.
