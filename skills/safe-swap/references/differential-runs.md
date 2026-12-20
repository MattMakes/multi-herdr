# Differential runs: prove old and new agree

Addition (not in the book). The book has no procedure that compares old and new outputs. This file gives one.

A differential run feeds the same inputs to the old implementation and the new one and compares what comes out. It checks equivalence on many more inputs than hand-written tests. It also closes the untested call site that sprout and wrap leave.

## The procedure

**When:** before you switch callers to a new implementation, and after a sprout or wrap whose call site has no test.

**Procedure:**

1. Keep both implementations callable in 1 process or 1 test: the abstraction of branch by abstraction, the 2 handlers of a strangler, or 2 builds of the program.
2. Choose the inputs (see "Input sources"). Check: you can name each source and its count.
3. Define what is compared (see "What counts as a difference"). Write the normalizations as code, not as a habit. Check: each normalization has a 1-line reason.
4. Run both on every input and record each difference with the input that caused it. Check: the run prints the count of inputs and the count of differences.
5. Triage each difference (see "Triage"). Check: each has a class.
6. Fix the new implementation, or record a decision for each accepted difference. Run again. Check: the count of unexplained differences is 0.
7. Keep the harness until the cutover ends. Delete it with the old path (`cutover-and-cleanup.md`).

**Why safe:** it measures agreement on the inputs that matter, not only on the cases someone thought of.

**Limits:** it shows that old and new agree on the inputs you ran, not on all inputs. It treats the old behavior as correct, so it cannot find a bug that both share. A harness that normalizes too much hides real differences.

**Debt:** the harness and its recorded inputs, until the cutover ends.

## The harness

Pseudo-code:

```text
compare(inputs, old, new, normalize):
    diffs = []
    for x in inputs:
        a = capture(old, x)        # value, or error kind and message
        b = capture(new, x)
        if normalize(a) != normalize(b):
            diffs.append((x, a, b))
    print(len(inputs), "inputs,", len(diffs), "differences")
    return diffs
```

Capture an error as a value too. An old error and a new success is a difference. So is a different error kind.

Rust. A fixed-seed generator needs no crate. This run finds a real difference: with a repeated code, the old source returns the first row and the new map keeps the last.

```rust
use std::collections::HashMap;

fn old_rate(rows: &[(String, u32)], code: &str) -> Option<u32> {
    rows.iter().find(|(c, _)| c == code).map(|(_, r)| *r)
}

fn new_rate(rows: &[(String, u32)], code: &str) -> Option<u32> {
    let map: HashMap<&str, u32> = rows.iter().map(|(c, r)| (c.as_str(), *r)).collect();
    map.get(code).copied()
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn random_rows(rng: &mut Rng) -> Vec<(String, u32)> {
    let codes = ["eu", "us", "jp"];
    let n = (rng.next() % 4) as usize;
    (0..n)
        .map(|_| (codes[(rng.next() % 3) as usize].to_string(), (rng.next() % 50) as u32))
        .collect()
}

pub fn differences(seed: u64, cases: usize) -> Vec<(Vec<(String, u32)>, String)> {
    let mut rng = Rng(seed);
    let mut diffs = Vec::new();
    for _ in 0..cases {
        let rows = random_rows(&mut rng);
        for code in ["eu", "us", "jp", "xx"] {
            if old_rate(&rows, code) != new_rate(&rows, code) {
                diffs.push((rows.clone(), code.to_string()));
            }
        }
    }
    diffs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_code_is_a_difference() {
        let diffs = differences(0x5eed, 500);
        assert!(!diffs.is_empty());
        let (rows, code) = &diffs[0];
        let hits = rows.iter().filter(|(c, _)| c == code).count();
        assert!(hits > 1);
    }
}
```

In a real run, the test asserts the opposite: `assert!(diffs.is_empty(), "{:?}", &diffs[..diffs.len().min(5)])`. Print the seed with each failure so a rerun gives the same inputs. If the project already uses a property-test library (`proptest`, `quickcheck`, `fast-check`), use it: it also shrinks a failing input to a small one.

TypeScript:

```typescript
type Rows = Array<[string, number]>;

const oldRate = (rows: Rows, code: string): number | undefined =>
  rows.find(([c]) => c === code)?.[1];

const newRate = (rows: Rows, code: string): number | undefined => new Map(rows).get(code);

function rng(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s ^= s << 13;
    s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5;
    s >>>= 0;
    return s;
  };
}

export function differences(seed: number, cases: number): Array<{ rows: Rows; code: string }> {
  const next = rng(seed);
  const codes = ["eu", "us", "jp"];
  const diffs: Array<{ rows: Rows; code: string }> = [];
  for (let i = 0; i < cases; i++) {
    const rows: Rows = Array.from({ length: next() % 4 }, () => [codes[next() % 3], next() % 50]);
    for (const code of [...codes, "xx"]) {
      if (oldRate(rows, code) !== newRate(rows, code)) diffs.push({ rows, code });
    }
  }
  return diffs;
}
```

## Input sources

Use more than 1. Best first:

1. **Recorded real inputs.** Log or capture the inputs that reach the old code in normal use: request bodies, files, queue messages, function arguments at the call site. Scrub private data (names, emails, tokens, ids that identify a person) before you store them. Never commit secrets or personal data.
2. **The characterization test inputs.** They already reach each branch the impact map names.
3. **Generated inputs.** A fixed-seed generator or a property-test library. Bias it toward edges: empty, 1 element, repeated keys, maximum sizes, unusual characters, boundary numbers.
4. **Mutated recorded inputs.** Take recorded inputs and change 1 field at a time to an edge value.

Check: the inputs reach each branch of the old code that the change touches. Use a coverage tool on the old code during the run if the project has one.

## What counts as a difference

Write the comparison as code. Compare each of these unless the task says it may change:

- Return values, compared in full. Not "is some", not "not empty".
- Errors: the kind, and the message when a user or a parser reads it.
- Side effects: files written, rows changed, messages sent, calls to other services. Capture them with a test double or a temporary directory, and compare them too.
- The order of side effects, when a reader can see the order.
- Output text that a user, a script or a parser reads: stdout, stderr, exit code, log lines a monitor matches.

Normalize only noise, and give each normalization a reason:

- Time stamps and durations: replace with a fixed token.
- Generated ids and random values: replace, or inject the same seed into both.
- Unordered collections: sort both sides, only when no caller depends on the order.
- Floating-point values: compare with a tolerance, only when the callers accept it.
- Temporary paths: replace the root with a token.

## Non-functional checks

The functional comparison misses these. Check each one the swap can change:

1. **Speed.** Time old and new on the same inputs, several runs each, in a release build. Compare the median and a high percentile. Check: the new one is within the budget the task sets. With no budget, report the numbers.
2. **Memory.** Compare the peak memory on the largest realistic input.
3. **Concurrency.** Run both under the same parallel load. Look for new lock waits, a deadlock, or a different result under contention.
4. **Resources.** File handles, connections and threads opened and closed. A new implementation that does not close what the old one closed leaks.
5. **Order of side effects.** Covered above, but check it again under concurrency.
6. **Error text and log output.** Covered above.

## Shadow runs

**When:** the code runs in production and recorded inputs are not enough.

**Procedure:**

1. Keep the old implementation serving every call.
2. Also call the new implementation with a copy of the same input, off the critical path. Discard its result.
3. Compare the 2 results and log each difference with a scrubbed input.
4. Make sure the shadow call has no side effect that a user or another system sees: no write, no message, no charge. Point its writes at a throwaway store, or turn them off. Check: a test proves the shadow path makes no external write.
5. Limit the shadow load so it cannot slow the old path (a sample rate, a timeout, a separate pool).
6. Stop the shadow run when the difference count is 0 for the period the task sets.

**Why safe:** users get only old results. The new one is measured on real traffic.

**Limits:** a side effect that leaks from the shadow path is a real incident. Writes are the hard part: you can compare them only as captured intents, not as real writes.

**Debt:** the shadow call and its logs. Remove them with the old path.

## Triage

Each difference is 1 of 4 things. Decide which before you change code.

1. **A bug in the new code.** The old output is what callers need. Fix the new code. Add the input as a regression test.
2. **A bug in the old code that a caller depends on.** The old output is wrong, but some caller relies on it. Keep the old behavior in the new code, and record the bug. A fix is a separate behavior change that needs a decision and its own commit.
3. **A bug in the old code that no caller depends on.** Do not fix it inside the swap. Ask for a decision: the swap promises the same behavior. If the decision is "fix", make it a separate behavior commit with its own test.
4. **Noise.** The difference is not observable by any caller (time stamps, map order nobody reads). Add a normalization with its reason. Check: the normalization does not hide another case.

When you cannot tell 1 from 2, look for callers of the field or value that differs (`change-impact-map`). If you still cannot tell, ask. Do not guess.

The duplicate-key case in the examples above: if any stored file has a repeated code, callers get a different rate. That is class 1 or 2. Make the new code keep the first row, or prove that no stored file has a repeated code.
