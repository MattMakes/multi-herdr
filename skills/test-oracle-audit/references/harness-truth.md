# Harness truth: coverage from intent, and fakes at the boundaries

Load this when the harness-truth matrix in `SKILL.md` has a column with no R, or when coverage is high and bugs still reach users. A coverage tool counts lines that ran. It does not count the behaviors that a test checked, or show whether the boundary in that test was real.

## 1. The intent-derived coverage map

Build the map from what the code must do, not from the code that exists. Code that nobody wrote has no lines, so line coverage cannot show it is missing.

1. **Collect the intent.** Read the sources that state behavior for the scope: the spec or ticket acceptance criteria, the API contract, user docs, the README, error messages that users see, and ADRs. Write each behavior as 1 line with an id: "B1: an expired session token gets a 401 and no data."
2. **Map each behavior to its tests.** For each behavior, list the tests that check it, the harness of each test, and whether that harness makes the behavior's boundary real (R or F, from the matrix).
3. **Join the oracle verdict.** Copy the verdict of each test from the audit: sound, suspect or vacuous.

| Behavior | Stated in | Tests | Harness | Boundary | Verdict | Gap |
|---|---|---|---|---|---|---|
| B1 | `docs/api.md` | `rejects_expired_token` | unit | F | sound | fake only |
| B2 | ticket acceptance criteria | none | | | | no test |

4. **Name the gaps.** A behavior has a gap when:
   - no test checks it;
   - every test that checks it is vacuous or suspect;
   - every test that checks it fakes the boundary where the behavior happens.

Check: each behavior has a row, and each gap is 1 of the 3 kinds above.

## 2. The boundary checklist

A fake is a claim about the real thing. For each column with no R, compare the fake with the real behavior on each line that applies. A line where the fake behaves differently, or where nobody knows, is a place where a bug survives.

**Clock**
- [ ] Time zones and daylight saving changes.
- [ ] Month ends, leap days and year ends.
- [ ] Wall clock against monotonic clock, and a wall clock that jumps back.
- [ ] Real durations of timeouts and retries, not a fake that returns at once.

**Files**
- [ ] Permissions, a missing folder, a read-only disk and a full disk.
- [ ] Partial writes and the atomic rename that should prevent them.
- [ ] Case-insensitive file systems, path separators, symbolic links and long paths.
- [ ] A file that another process holds open or locks.

**Database**
- [ ] The same engine and dialect as production. An in-memory engine of another kind is a fake.
- [ ] Transaction isolation, and 2 writers on 1 row.
- [ ] Unique and foreign key violations, and the error that each one returns.
- [ ] Null handling, collation, sort order, and numeric and time precision.
- [ ] The schema after all migrations, not a schema that the test builds by hand.
- [ ] A dropped connection in the middle of a transaction.

**External services**
- [ ] The real error codes and error bodies, rate limits and timeouts.
- [ ] Pagination, partial results and eventual consistency.
- [ ] Expired or revoked credentials.
- [ ] The real response shape: compare the fake's response with a recorded real response.

**Process and environment**
- [ ] A missing or empty environment variable, and the working folder.
- [ ] Exit codes, signals, and output buffering on standard output and standard error.
- [ ] Locale and character encoding.

**Concurrency**
- [ ] 2 callers at the same time, cancellation, and a callback that runs in another order.
- [ ] A lock or queue that the fake makes single-threaded.

**Wire format**
- [ ] A round trip through the real serializer, not a hand-built object.
- [ ] Unknown fields, missing optional fields and unknown enum values.
- [ ] Text encoding, large payloads and number precision.

Check: each line that applies has a result: same, different (a finding), or unknown (a finding).

## 3. Check a fake against the real thing

Use the first method that the project can run:

1. **A shared contract test.** Run 1 set of assertions against the fake and against the real thing, for example a real database in a local container. A difference is a finding against the fake.
2. **A recorded real response.** Compare the fake's output with a response that the real service returned. Record the date of the recording.
3. **The provider's documentation.** Compare the fake with the documented behavior, and mark the result unverified.

## 4. Decide for each gap

- **Add 1 narrow test with the real boundary** when the behavior matters and the real thing runs locally.
- **Add a shared contract test for the fake** when many tests depend on the fake and the real thing runs in 1 place.
- **Record and accept** when the real thing cannot run in tests. Name the behavior, the fake, and what would show the bug in production.

Report the coverage map, each column with no R, the checklist results for its fake, and the decision for each gap.
