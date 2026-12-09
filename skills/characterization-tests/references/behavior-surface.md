# The whole behavior surface

Addition (not in the book). The book records return values and the text a fake display received. A caller can depend on much more than the return value. A refactor that keeps the return value and changes a side effect still breaks a caller. This file lists each part of the behavior surface and how to pin it.

## Procedure

1. For each test point of the map, list what a caller or a user can observe. Use the checklist below. Check: each item of the checklist is marked "pinned", "not observable here" or "not pinned, reason".
2. For each observable item, write a characterization test with the record loop, or add it to a golden master output. Check: a deliberate break of the item fails a test.
3. Copy the result into the coverage table (see [stop-rule-and-coverage.md](stop-rule-and-coverage.md)).

## The checklist

1. **Return values.** All fields, not only the ones the change touches. A deep equality on the whole value pins fields that the change does not touch, and that is correct for a refactor. When the result is a list of references or of large records, map each item to its identity (an id or a name) and assert the list in order, plus the fields the change can alter. The order of a returned list is behavior.
2. **Mutation of the inputs.** A function that takes a mutable reference, a mutable object or an array can change it. Record the input after the call too.
3. **Mutation of state.** Fields of the object, module state, statics, caches, global registries. Record the state after the call through the public interface. Read private state only through a sensing variable.
4. **Files.** Files created, changed, deleted, renamed; their content, their names and their permissions when a consumer reads them. Run the unit in a fresh temp directory and record the directory tree and the file contents after the call.
5. **Databases.** Rows inserted, updated, deleted; the order of statements when a trigger or a constraint depends on it; transactions committed or rolled back. Use a real throwaway database when the project has one for tests, or a fake store. Record the rows after the call.
6. **Network.** Requests sent: method, path, headers the server reads, body. Record them with a fake client or a local stub server. Pin the request, not the exact bytes, unless the server reads the exact bytes.
7. **Messages and events.** Messages put on a queue, events emitted, callbacks called, with their order when a consumer depends on it.
8. **Logs and printed output.** Pin a log line only when a consumer reads it: an operator alert, a log parser, a test of another team, a user who reads the CLI output. Do not pin a debug log that nobody reads, because it makes the refactor fail for no reason. Write down which case each log line is.
9. **Errors.** The error type or variant, the error message when a caller or a user reads it, the error code, and which errors are returned versus thrown.
10. **Panics and exceptions.** Which inputs make the code crash, with which message. A crash is behavior: a caller can depend on it to stop bad input.
11. **Exit codes and process output.** For a program: the exit code, stdout, stderr, and their separation. A caller in a shell script reads them.
12. **Environment changes.** Environment variables set, the current directory changed, signal handlers installed, child processes started and left running.
13. **Performance and resources.** See the section below.

## Errors, panics and exceptions

Rust. Assert the variant with `matches!` and the message with `to_string()`. The message is behavior when a user reads it.

```rust
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum ParseError {
    Empty,
    BadDigit(char),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty input"),
            ParseError::BadDigit(c) => write!(f, "bad digit {c:?}"),
        }
    }
}

pub fn parse_qty(s: &str) -> Result<u32, ParseError> {
    if s.is_empty() {
        return Err(ParseError::Empty);
    }
    let mut n: u32 = 0;
    for c in s.chars() {
        let d = c.to_digit(10).ok_or(ParseError::BadDigit(c))?;
        n = n * 10 + d;
    }
    Ok(n)
}

pub fn panic_message<F: FnOnce() + std::panic::UnwindSafe>(f: F) -> String {
    let err = std::panic::catch_unwind(f).expect_err("expected a panic");
    if let Some(s) = err.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = err.downcast_ref::<String>() {
        s.clone()
    } else {
        String::from("<panic with no message>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_is_a_bad_digit_error_with_its_message() {
        let err = parse_qty("4x").unwrap_err();
        assert!(matches!(err, ParseError::BadDigit('x')));
        assert_eq!(err.to_string(), "bad digit 'x'");
    }

    #[test]
    #[should_panic(expected = "overflow")]
    fn eleven_digits_overflow_in_a_debug_build() {
        let _ = parse_qty("99999999999");
    }
}
```

The overflow test shows a trap. Integer overflow panics in a debug build and wraps in a release build (the default profiles). The test passes under `cargo test` and the release binary returns a wrong number. Pin the debug behavior, mark it suspicious, and note the release behavior in the coverage table. `panic_message` reads the message of a panic in a test that must continue after it.

TypeScript. Assert the error class and the message. `assert.throws` with a validation object checks both.

```typescript
import assert from "node:assert/strict";

export class ParseError extends Error {}

export function parseQty(s: string): number {
  if (s === "") {
    throw new ParseError("empty input");
  }
  const n = Number(s);
  if (!Number.isInteger(n)) {
    throw new ParseError(`bad number ${JSON.stringify(s)}`);
  }
  return n;
}

export function characterizeErrors(): void {
  assert.throws(() => parseQty(""), { name: "Error", message: "empty input" });
  assert.throws(() => parseQty("4x"), (e: unknown) => e instanceof ParseError);
  assert.equal(parseQty(" 4 "), 4);
}
```

The last line pins a surprise: `Number(" 4 ")` trims spaces, so the function accepts padded input. A rewrite with `parseInt` or a regular expression can change it. The `name` is `"Error"` because the subclass does not set it. A refactor that sets `name` changes what a logger prints.

For an asynchronous function, assert the rejection: `await assert.rejects(promise, ...)` with `node:assert`, or `await expect(promise).rejects.toThrow(...)` in Jest and Vitest. A missing `await` makes the test pass with no check.

## Files and processes

Pseudo-code for a unit that writes files:

```text
test "export writes 2 files":
    dir = new empty temp directory
    run export(dir, sample_input)
    assert sorted list of files under dir == ["out/data.csv", "out/summary.txt"]
    assert content of "out/data.csv" == recorded value
    assert content of "out/summary.txt" == recorded value
    delete dir
```

Pseudo-code for a program:

```text
test "unknown flag":
    result = run program with args ["--nope"], empty stdin, fixed environment
    assert result.exit_code == 2
    assert result.stdout == ""
    assert result.stderr == recorded value
```

In Rust, an integration test in `tests/` finds the binary of its own package with `env!("CARGO_BIN_EXE_<name>")` and runs it with `std::process::Command`. In TypeScript, `child_process.spawnSync` returns `status`, `stdout` and `stderr`.

## Performance and resources

A caller can depend on speed and on resource use: a timeout upstream, a memory limit in a container, a file-handle limit. Treat these as behavior when a limit exists outside the code.

Procedure:

1. Find the limits that apply to the test point: timeouts of callers, memory limits, rate limits, handle limits. Check: each limit has a source (a config file, a contract, an incident report). With no limit outside the code, record "no performance contract" and stop here.
2. Measure the present behavior on a fixed input of a realistic size: wall time (median of 5 runs or more), peak memory, number of queries, number of requests, number of open files. Check: the numbers and the command that produced them are in the coverage table.
3. Prefer counts to times. A count of database queries or of network requests is deterministic. Pin it with a fake that counts calls. A time is noisy.
4. For a time, set a budget with a wide margin, for example 3 times the measured median. Check: 10 runs pass the budget. A tight budget makes a flaky test.
5. Run time budgets as a separate test group, in a build with optimizations on, on a quiet machine. Do not mix them with the fast characterization tests.
6. For resource leaks, run the unit many times in a loop and assert that the count of open handles, threads or connections returns to its start value.

The book does not cover this part. A performance regression after a refactor is a behavior change for the caller that hits the timeout.
