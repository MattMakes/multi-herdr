# Hidden inputs

Addition (not in the book). The book shows classes, globals and libraries as dependencies. In modern code the most common blockers are inputs that a function reads without a parameter: the clock, randomness, the environment, the file system, subprocesses, the network and the database. A test that does not control them is slow, flaky, or wrong on some days.

The general rule: make the hidden input a parameter, a field, or a trait or interface at the boundary. Keep the real source as the default, so production does not change. Then the test passes a fixed value.

## How to find hidden inputs

1. Read the function and every function it calls inside the change area. Mark each read of: the current time, a random source, an environment variable, a path on disk, a child process, a socket or an HTTP client, a database handle, a thread or a task spawn.
2. Run the test 2 times, at different times of day if the code reads the date. Check: a result that differs between runs names a hidden input.
3. Run the test with a different working directory, a different time zone, and an empty environment. Check: each failure names a hidden input.

## Clock

**Seam:** a clock trait or interface with `now()`, passed in. Or a function value that returns the time. The production default reads the system clock.

**Procedure:**

1. Find each read of the current time in the change area. Check: a list of lines.
2. Add a clock parameter or field with the system clock as its default (Parameterize Constructor or Parameterize Method). Copy the old expression into the default exactly.
3. Replace each read with a call to the clock. Check: a search for the old time call finds it only in the default.
4. In the test, pass a fixed clock. For code that waits, pass a clock the test can move forward.

**A global clock with a test hook.** Some code reads 1 shared clock that a test can pin, through a setter or an environment variable. That is a global seam. Use it only when tests that pin it cannot run in parallel with tests that read it. Else pass `now` as a parameter (Parameterize Method) to the function under test, and keep a wrapper that reads the shared clock.

**Limits:** time zone and locale are also hidden inputs. Fix them in the test or pass them in. A sleep in the code under test is a clock use too: route it through the same seam, or the test is slow.

```rust
use std::time::{Duration, SystemTime};

pub trait Clock {
    fn now(&self) -> SystemTime;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

pub struct Token<C: Clock = SystemClock> {
    issued: SystemTime,
    ttl: Duration,
    clock: C,
}

impl Token<SystemClock> {
    pub fn issue(ttl: Duration) -> Self {
        Token::issue_with(ttl, SystemClock)
    }
}

impl<C: Clock> Token<C> {
    pub fn issue_with(ttl: Duration, clock: C) -> Self {
        Token { issued: clock.now(), ttl, clock }
    }

    pub fn is_valid(&self) -> bool {
        match self.clock.now().duration_since(self.issued) {
            Ok(age) => age < self.ttl,
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::time::UNIX_EPOCH;

    struct Manual(Cell<SystemTime>);

    impl Clock for &Manual {
        fn now(&self) -> SystemTime {
            self.0.get()
        }
    }

    #[test]
    fn a_token_expires_at_its_ttl() {
        let clock = Manual(Cell::new(UNIX_EPOCH + Duration::from_secs(100)));
        let token = Token::issue_with(Duration::from_secs(10), &clock);
        clock.0.set(UNIX_EPOCH + Duration::from_secs(109));
        assert!(token.is_valid());
        clock.0.set(UNIX_EPOCH + Duration::from_secs(110));
        assert!(!token.is_valid());
    }
}
```

```ts
export type Clock = () => number;

export function isFresh(
  issuedMs: number,
  ttlMs: number,
  now: Clock = () => Date.now(),
): boolean {
  return now() - issuedMs < ttlMs;
}

export const fresh: boolean = isFresh(100, 10, () => 109);
export const stale: boolean = isFresh(100, 10, () => 110);
```

## Randomness

**Seam:** pass the random source in, as a generator object or a function. In the test, pass a seeded generator or a fixed sequence.

**Procedure:** the same as the clock. Find each draw, add a parameter with the real source as default, route each draw through it, and pass a fixed source in the test.

**Limits:** a seed fixes the sequence only for 1 version of the generator library. Assert on properties of the result, or use a fixed sequence that you write, when the test must survive a library upgrade. Unique ids (UUIDs) are random too.

## Environment

**Seam:** read the environment once, at the edge, into a configuration value. Pass the value in.

**Procedure:**

1. Find each read of an environment variable in the change area.
2. Move each read to the entry point. Pass the value, or a config struct, down as a parameter. Keep a wrapper with the old signature that reads the environment and calls the new function.
3. In the test, call the new function with the value.

**Limits:** setting a process environment variable in a test is a global seam: every test in the process sees it. Avoid it under parallel tests. Some languages also mark it unsafe in threaded code.

## File system

**Seam options, from best to worst:**

1. Split the logic from the I/O: a pure function takes the file contents and returns the result. A thin function reads and writes (WELC ch 19, the same split as for procedural code).
2. Pass the paths in. In the test, use a new temporary directory for each test, and delete it after. The real file system is fast enough for most tests.
3. A file-system trait or interface with an in-memory fake, when the code walks directories or checks permissions that the test cannot set up.

**Limits:** never use a fixed path such as `/tmp/x` in a test. 2 parallel tests then share it. A relative path depends on the working directory of the test runner.

## Subprocess

**Seam:** a runner trait or interface with 1 method, for example `run(program, args) -> output`. The real one starts the process. The fake records the command and returns a canned output and exit code.

**Seam that often exists already:** the program path. When the caller passes the path of the program, or reads it from configuration, a fake program is a seam with no production edit. It is a link seam at the level of processes.

1. Write a small script in a new temporary directory. It appends its arguments to a file in that directory, prints a canned output, and exits with a code the test chooses.
2. Answer every call the code makes to the program, not only the main one. A version probe or a help call needs its own canned answer, or the code takes a different path.
3. Pass the script's path in place of the real program. Read the argument file in the assertions.

**Procedure when no such seam exists:** extract the process start into the runner (Extract and Override Call, or Adapt Parameter for a process API you cannot fake). Pass the runner in. In the test, assert on the recorded program and arguments, and on how the code handles each canned exit code.

**Limits:** the fake does not prove that the real program accepts those arguments. Add 1 test that runs the real program when it is cheap and present, and skip it with a message when it is not.

## Network

**Seam options:**

1. A client trait or interface with the operations the code uses (Skin and Wrap, [libraries.md](libraries.md)). A fake returns canned responses.
2. A local test server on a port the operating system picks (port 0). The code gets the address as a parameter.

**Limits:** a fake client does not test timeouts, partial reads or retries. A local server can. Never call a real outside service from a unit test.

## Database

**Seam options:**

1. A repository trait or interface with the queries the code uses, and an in-memory fake.
2. An in-memory or embedded database of the same engine, created new for each test.
3. The real engine in a container or a local install, with 1 transaction for each test that the test rolls back at the end.

**Limits:** an in-memory fake does not check the SQL. A different engine has a different dialect. Use option 3 for the queries themselves, and option 1 for the logic around them. Add a contract test that runs against the fake and the real engine ([libraries.md](libraries.md)).

## Async and concurrency

- A trait with `async` methods, or an interface that returns promises, is still a seam. In Rust, a trait with `async fn` cannot be used as `dyn` without boxing the futures. Use a generic parameter.
- A fake that is shared between tasks or threads must be thread-safe: a mutex or an atomic around its records.
- Code that spawns a thread or a task can outlive the test. Give it a handle that the test awaits or joins, or a channel the test reads, before the assertions.
- A test that waits on real time is slow and flaky. Route sleeps and timers through the clock seam.
- Read records only after the work completes. An assertion that races the work passes or fails at random.

## Global seams under parallel tests

The book assumes tests run 1 after another. Modern runners run tests in parallel: in threads of 1 process (Rust), or in workers per file with shared state inside each file (Jest, Vitest). Every technique that sets a global is then a risk: Introduce Static Setter, a module-level override, a replaced function pointer, Text Redefinition, a set environment variable, a global instance from Encapsulate Global References.

Rules:

1. Prefer a seam that is not global: a parameter, a field, a generic, or a function value. Check: the fake reaches the code under test with no global write.
2. If a global seam is the only option, make it local to the thread or the test: a thread-local override in Rust ([rust.md](rust.md)), a module mock scoped to 1 test file in TypeScript ([typescript.md](typescript.md)).
3. Restore the global after each test, in teardown that runs even when the test fails.
4. If the code moves work to another thread or task, a thread-local override does not reach it. Run those tests serially (for example 1 test thread, or a test group that the runner runs alone), and say why next to the test.
5. Prove isolation: run the suite 3 times, in parallel, and in a different order if the runner can shuffle. Check: the same result each time.
