# Golden master tests

Addition (not in the book). The book records 1 value per assertion. A golden master records a whole output (a report, a file, an HTTP response, the stdout of a command) and compares the next run with it. It is the record loop at a pinch point: few tests, many effects. The other names are approval test and snapshot test.

## When to use it, and when not

Use it:

- at a pinch point from `impact-map.md`, where 1 output carries the effects of many change points.
- when the output is large and structured, so that 1 assertion per field would take hours.
- before a rewrite, when the unit tests would pin internal structure that the rewrite removes.

Do not use it:

- as the only test of a branch you will change. A golden master shows that something differs, not which change point caused it. Add a unit-level test for each changed branch.
- when the output has a part that you cannot make stable. Scrub it first (see below and [nondeterminism.md](nondeterminism.md)), or choose a smaller output.
- for a value that a reader must understand from the test. A golden file is hard to review. Put the important facts in named unit tests.

## Procedure

1. Choose the pinch point and the output. Check: the output contains each effect that the map ranks high at this point. If an effect is not in the output, add it to the captured data (for example, the files written plus the stdout).
2. Choose the inputs. Start with a set that reaches each branch you will change. Check: a coverage run or a temporary fault proves each changed branch runs (see [stop-rule-and-coverage.md](stop-rule-and-coverage.md)).
3. Make the output stable. Inject the clock, the random source and the id source, or scrub them (below). Check: 2 runs in a row give identical bytes.
4. Record. Run the test with no expected file. It fails, because the file is missing. Run it in record mode. Check: the expected file exists and you read it in full once.
5. Read the expected file as a reviewer. Look for values that look wrong. Treat each one as a suspicious behavior (see `record-loop.md` section 6). Check: you can explain each section of the file.
6. Prove the test can fail. Make a deliberate break at a change point, run the test, read the diff it prints, revert the break. Check: the test fails, and the diff points at the changed value.
7. Commit the test and the expected file together in a test-only commit.

## A golden master with no snapshot library

A snapshot library is not required. A checked-in expected file and a byte comparison do the same job. Obey the dependency rules of the project: if a new test dependency needs approval, use this form.

The pattern:

1. The expected file lives next to the test, for example `tests/golden/<test-name>.txt`.
2. The test computes the actual output as text, scrubs it, and compares it with the file.
3. An environment variable switches the test to record mode. In record mode the test writes the file and passes. The variable is never set in CI.
4. On a difference, the test fails and prints both values, or the first line that differs.

Rust:

```rust
use std::path::Path;

pub fn check_golden(path: &Path, actual: &str) {
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, actual).expect("write golden file");
        return;
    }
    let expected = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!(
            "cannot read golden file {}: {e}. Record it with UPDATE_GOLDEN=1, then review it",
            path.display()
        )
    });
    if expected != actual {
        let line = expected
            .lines()
            .zip(actual.lines())
            .position(|(e, a)| e != a)
            .map_or(expected.lines().count().min(actual.lines().count()), |i| i);
        panic!(
            "output differs from {} at line {}\nexpected: {:?}\nactual:   {:?}",
            path.display(),
            line + 1,
            expected.lines().nth(line),
            actual.lines().nth(line)
        );
    }
}
```

TypeScript:

```typescript
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import assert from "node:assert/strict";

export function checkGolden(path: string, actual: string): void {
  if (process.env.UPDATE_GOLDEN) {
    writeFileSync(path, actual);
    return;
  }
  if (!existsSync(path)) {
    throw new Error(`missing golden file ${path}. Record it with UPDATE_GOLDEN=1, then review it`);
  }
  assert.equal(actual, readFileSync(path, "utf8"), `output differs from ${path}`);
}
```

With a snapshot library (`insta` in Rust, `toMatchSnapshot` and `toMatchInlineSnapshot` in Jest and Vitest), the library does steps 2 to 4 of the pattern. The rules below still apply.

## Scrubbers

A scrubber replaces each unstable part of the output with a fixed placeholder before the comparison. Prefer injection to scrubbing: an injected clock gives a real, checkable value, and a scrubbed one hides it. Scrub only what you cannot inject.

Rules:

1. Scrub to a placeholder that names the kind: `<TIME>`, `<UUID>`, `<TMP>`. Never scrub to an empty string. The placeholder keeps the fact that a value was there.
2. Number repeated values: `<UUID-1>`, `<UUID-2>`. Then the test still sees that 2 fields hold the same id.
3. Scrub a known value (the temp directory of the test, the host name) by exact replacement before any pattern.
4. Check each scrubber on a sample: it must change the unstable part and nothing else.

Rust, with no regular-expression crate. It replaces each token of the UUID shape `8-4-4-4-12` hex digits:

```rust
pub fn scrub_uuids(text: &str) -> String {
    let mut seen: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 36 <= bytes.len() && is_uuid(&text[i..i + 36]) {
            let id = text[i..i + 36].to_string();
            let n = match seen.iter().position(|s| *s == id) {
                Some(p) => p + 1,
                None => {
                    seen.push(id);
                    seen.len()
                }
            };
            out.push_str(&format!("<UUID-{n}>"));
            i += 36;
        } else {
            let ch = text[i..].chars().next().expect("index is on a char boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn is_uuid(s: &str) -> bool {
    s.bytes().enumerate().all(|(i, b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}
```

TypeScript:

```typescript
export function scrub(text: string, tmpDir: string): string {
  const ids = new Map<string, number>();
  return text
    .split(tmpDir).join("<TMP>")
    .replace(/\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z/g, "<TIME>")
    .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi, (id) => {
      if (!ids.has(id)) {
        ids.set(id, ids.size + 1);
      }
      return `<UUID-${ids.get(id)}>`;
    });
}
```

## The review rule for an update

A changed golden file is a change of behavior. A blind update deletes the protection of the test.

1. Never run record mode to make a red test green without reading the diff.
2. Before an update, write down which part of the diff the planned change explains. Check: each changed line of the expected file maps to a planned behavior change.
3. During a refactor (structure commits only), the golden file must not change. A diff during a refactor is a bug in the refactor. Revert the refactor step. Do not update the file.
4. Commit an update only in a behavior commit, with the reason in the commit message.
5. An update that also changes lines the plan does not explain is 2 changes. Stop and find the cause of the extra lines.

## Inputs from recorded data

Real inputs reach cases nobody thinks of. Take them from production logs, captured requests or a copy of a database, with these rules:

1. Get permission from the data owner before you copy production data. Check: the permission is written in the ticket or the report.
2. Remove or replace personal and secret data before the data enters the repository: names, email addresses, phone numbers, addresses, account numbers, tokens, keys, passwords, free text. Replace a value with a fake value of the same shape and length, so the code takes the same path. Check: a search for `@`, for known customer names and for key prefixes finds nothing.
3. Keep the same replacement for the same value across the whole set, so joins and duplicates still behave the same.
4. Do not commit data you cannot clean. Keep it outside the repository, and record only the scrubbed output.
5. Reduce the set: keep 1 input per distinct path. Check: with each removed input, the coverage of the changed lines stays the same.

## Property tests that compare old and new

A property test runs many generated inputs and checks a rule for each. For characterization, the rule is: the old code and the new code give the same output. The record loop needs no expected value here, because the old code is the oracle.

Procedure:

1. Keep a copy of the old function, unchanged, next to the new one, in test code or behind a test-only path. Check: the copy is byte-identical to the code before the change.
2. Write a generator with a fixed seed. Generate the extremes on purpose as well as random values.
3. For each input, compare the full output of both, including errors and panics.
4. On a failure, print the seed and the input. Turn the input into a named unit test.
5. Delete the old copy when the change is complete.

This is close to a differential run, which `safe-swap` covers for whole components and for production traffic. Use this form for 1 function inside a test run.

Rust, with no crate. A small xorshift generator:

```rust
pub struct Rng(u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

pub fn old_bucket(n: u32) -> u32 {
    if n < 10 { 0 } else if n < 100 { 1 } else { 2 }
}

pub fn new_bucket(n: u32) -> u32 {
    match n {
        0..=9 => 0,
        10..=99 => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_bucket_agrees_with_old_bucket() {
        let seed = 0x9E37_79B9_7F4A_7C15;
        let mut rng = Rng(seed);
        let mut inputs = vec![0, 9, 10, 99, 100, u32::MAX];
        inputs.extend((0..10_000).map(|_| (rng.next() % 1_000) as u32));
        for n in inputs {
            assert_eq!(new_bucket(n), old_bucket(n), "seed {seed:#x}, input {n}");
        }
    }
}
```

TypeScript:

```typescript
import assert from "node:assert/strict";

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

export function compareOldAndNew(
  oldFn: (n: number) => string,
  newFn: (n: number) => string,
  seed: number,
): void {
  const next = rng(seed);
  const inputs = [0, -1, 1, Number.MAX_SAFE_INTEGER, NaN];
  for (let i = 0; i < 10_000; i++) {
    inputs.push(next() % 1000);
  }
  for (const n of inputs) {
    assert.equal(newFn(n), oldFn(n), `seed ${seed}, input ${n}`);
  }
}
```

A property-test library (`proptest` in Rust, `fast-check` in TypeScript) adds shrinking: it reduces a failing input to a small one. Use it if the project has it or allows it.

**Limits.** The generator decides what is tested. Random integers seldom hit a boundary, so add the boundaries by hand. Agreement on 10 000 inputs is evidence, not proof.

## Debt

- Expected files grow stale when behavior changes on purpose. Each update needs a review.
- A golden master at a high level stays slow. After the refactor, replace it with unit tests at the new seams where you can. See [life-cycle.md](life-cycle.md).
