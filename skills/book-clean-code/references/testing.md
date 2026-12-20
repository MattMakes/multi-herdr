# Unit tests

Judge test code by the same bar as production code: clear names, no repeated
decisions, 1 level of abstraction in each function.

## Shape of a test

- Each test fails on a fault that you can name. It runs real code and checks
  1 behavior.
- 3 parts: arrange the inputs, act once, assert the result. Use as many
  asserts as that 1 behavior needs.
- The name states the scenario and the expected outcome:
  `rejects_order_when_cart_is_empty`, not `test2`.
- Delete a test that repeats the implementation, checks only a mock, or
  exists for coverage.

## Properties to check

| Property | What it means |
|----------|---------------|
| Fast | The unit suite finishes in seconds. |
| Independent | No test needs another test to run first. Any order gives the same result. |
| Repeatable | Same result on a laptop, in CI and offline. |
| Self-checking | The test passes or fails on its own. Nobody reads the output to decide. |
| Timely | Written with the code it covers, not weeks later. |

## Recommend

- Builder helpers for test data (`an_order().with_items(3).build()`).
- Table-driven tests when many inputs share 1 check.
- A test for each failure path that the code handles, not only the happy path.
- Boundary tests: empty input, exactly 1 item, the maximum size, and the
  values just below and just above each limit.
- Control time, randomness, network, file storage and environment variables
  inside the test (fake clock, fixed seed, stub server, temp folder).

## Test-first cycle

For questions on test-first work: write 1 test that fails, write the least
code that makes it pass, then clean up the code and the test while all tests
stay green. Repeat.

## Worked example: order dependency

Input: 2 tests. The first creates a record and stores it in a shared variable.
The second reads that variable.

Fix: flag the dependency on run order. Each test builds its own record with a
test data builder, so either test can run alone or first.
