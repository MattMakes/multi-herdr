# Range check and proof report

Read this when 2 base runs do not match byte for byte (Method step 3), and when you write the
report of a proof (Method step 12).

## Range check

A range check is not an identity proof. Use it only when the base runs cannot match.

1. Run the base 5 times. Record the minimum and the maximum of each compared value.
2. If a value differs between 2 base runs by more than 1% of its mean, find the drift source
   before you change code. A proof against a noisy reference proves nothing.
3. The changed run passes only when each value is inside the recorded range.
4. The report says that the proof is a range check, and gives the range of each value.

## Proof report

Write these fields:

- The baseline test counts and the final test counts.
- The reference type, and its hash before and after.
- The paired timings of a speed change.
- The recorded range of a range check.
- What the reference does not cover.

Check: the report names each reference hash and each test count, and a reader can rerun the
proof from it.
