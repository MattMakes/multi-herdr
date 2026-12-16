# CI settings and regression pins

## Two profiles

Pull-request CI must give the same result for the same code. Local runs and a
scheduled (for example nightly) job should search wider with fresh
randomness. Keep both, and choose between them with an environment variable
the CI job already sets.

### Hypothesis

```python
import os
from hypothesis import settings

settings.register_profile("ci", derandomize=True, max_examples=100)
settings.register_profile("nightly", max_examples=2000)
settings.register_profile("dev", max_examples=200)
settings.load_profile(os.environ.get("HYPOTHESIS_PROFILE", "dev"))
```

- `derandomize=True` derives the inputs from the test itself, so every run of
  the same code draws the same cases.
- `max_examples` sets how many cases each property runs. Fit it to the CI time
  budget the user gave.
- Put this in `conftest.py` (pytest) or the test package's setup module.
- To replay one failure, pin the falsifying example that the report prints
  with `@example(...)`. With `print_blob=True` in the profile, the report
  also prints a `@reproduce_failure(...)` line that replays the exact case.

### proptest

- Set the case count with `ProptestConfig { cases: 256, ..ProptestConfig::default() }`
  in `#![proptest_config(...)]`, or with the `PROPTEST_CASES` environment
  variable for the nightly job.
- Fix the random source in pull-request CI with the `PROPTEST_RNG_SEED`
  environment variable (or the `rng_seed` config field) where the project's
  proptest version supports it.
- proptest writes each failing seed to a file under `proptest-regressions/`
  next to the test source, and replays those seeds first on every run. Commit
  these files if the repository's rules allow it.

### fast-check

- Pass `{ seed, numRuns }` to `fc.assert`, or call
  `fc.configureGlobal({ seed: 42, numRuns: 100 })` in the test setup file for
  the pull-request profile.
- A failure report prints `seed` and `path`. Pass both back to `fc.assert` to
  replay the exact case.
- For the nightly profile, leave the seed unset and raise `numRuns`.

## Pin every shrunk failure

Random search may not find the same bug again. Once a rule breaks and the
library has reduced the input to a small case, keep that case so it runs on every
commit:

- Hypothesis: `@example(...)` on the property, above `@given`.
- fast-check: the `examples` option of `fc.assert`, for example
  `{ examples: [[[[10, 18], [12, 14]]]] }` for a property of one argument.
- proptest: a plain `#[test]` function that calls the same check with the
  shrunk input. The regressions file alone is not enough when the seed format
  or strategy later changes.
- Any library: a named unit test, named after the bug it guards.

## Stored example data

Hypothesis keeps an example database (by default in `.hypothesis/`). proptest
keeps `proptest-regressions/`. Follow the repository's existing ignore and
commit rules for these folders. If the repository has no rule yet, tell the
user the choice and its effect, and let them decide. The explicit pins above
are what make a regression permanent. Do not rely on the database alone.

## Flaky property tests in CI

A job whose property test goes red, then green when rerun on identical code,
has 1 of 2 causes. Tell them apart first:

1. Get the shrunk input (or the replay blob or seed, where the library
   prints one) from the CI log, and pin it as a fixed example.
2. Replay the pinned input several times on the same code.
3. Red only on some replays: the body is nondeterministic (shared state, a
   race, a deadline or the clock). Make it pure as in `generators.md`. A
   seed setting does not fix this.
4. Red on every replay: the job lacked a fixed seed or stored example.
   Switch pull-request CI to the fixed-seed profile, and keep the wide
   random profile for local and nightly runs with its replay data printed
   on failure.

## Handing over

When the new tests need a library or a setting that the project does not have
yet (for example no generative library in the test dependencies):

- Tell the user the library name, a version range, where it goes, and the
  settings the tests expect.
- The user installs the package. Do not install it. Run the tests only as
  the project's rules ask; when they did not run, label them unverified.
