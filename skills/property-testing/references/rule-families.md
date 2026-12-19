# Rule families

A good property says something true about the output without repeating the
arithmetic that produced it. Go through each family below and keep the ones
that fit the function. Write the independence reason next to each rule you
keep.

## The mirror test: reject it

A check that computes `expected` with the same expression as the production
code is a mirror. When the expression is wrong, the code and the test are wrong
in the same way, and the check passes. It fails only when the code moves away
from the copy, so it cannot catch an error in the expression it copies.

Example. A user wants to test `round_price(x)` by asserting
`round_price(x) == round(x * 100) / 100`, which is the body of the function.
Refuse it, explain why, and offer rules like these:

- Stability: rounding a price that is already rounded leaves it unchanged,
  `round_price(round_price(x)) == round_price(x)`.
- Bounded error: `abs(round_price(x) - x)` is at most half a cent. Use exact
  decimal types or an explicit tolerance for binary floats.
- Grid: the result times 100 is a whole number.
- Monotonic: if `a <= b` then `round_price(a) <= round_price(b)`.

## 1. Inverse pairs (round trip)

When the code has two halves that undo each other (encode and decode,
serialize and parse, compress and expand), decoding an encoded value must give
back the input.

- Also check canonical form when it applies: if several strings decode to the
  same value, encoding that value always gives the one canonical string, so
  `encode(decode(s)) == s` holds for canonical `s`.
- Generate from the value side for the round trip, and from the text side for
  the canonical rule.

Example, a base-32 codec in Node with fast-check:

```js
fc.assert(fc.property(fc.uint8Array({ maxLength: 64 }), (bytes) => {
  expect(decode(encode(bytes))).toEqual(bytes);
}));
```

Then add a canonical-form rule: for each encoded string `s`, `encode(decode(s))`
equals `s`. Generate non-canonical spellings (lower case, extra padding) if
the decoder accepts them, and check that they decode to the same bytes.

## 2. Reference model (test oracle)

Write a slow, plain implementation that is obviously right, and compare it to
the code under test, using only tiny inputs. Brute force is fine: enumerate points, sort
with the built-in sort, loop over every day. The model must use a different
method from the production code, or it is a mirror.

## 3. Idempotence and output shape

Applying the operation to its own output changes nothing:
`f(f(x)) == f(x)`. Pair this with shape rules on the output: sorted, no
duplicates, no overlaps, within bounds, length within limits, every element
taken from the input.

## 4. Metamorphic relations

Change the input in a controlled way and predict how the output must change:

- Reorder the input: the output stays the same (for order-free functions).
- Split the input in two and combine the partial results: same as one call.
- Scale or shift every value: the output scales or shifts the same way.
- Add an element that the function must ignore: the output does not change.

These rules need no expected value at all, so they suit code whose correct
answer is hard to compute.

## 5. Stateful model testing

For an object with operations (a cache, a queue, a store, a protocol), draw a
random sequence of commands and run it against the real system and against a
tiny in-memory model. After every command, compare observable state and
return values.

- Hypothesis: subclass `RuleBasedStateMachine`, mark each command with
  `@rule`, check model agreement with `@invariant`, and expose the test as
  `TestMachine = Machine.TestCase`.
- fast-check: describe each command as a class with `check`, `run` and
  `toString`, draw a sequence with `fc.commands([...])`, and run it with
  `fc.modelRun` (or `fc.asyncModelRun`).
- proptest: draw a `Vec` of an enum of commands and replay it against both
  the system and the model. The `proptest-state-machine` crate is an option
  only if the project already uses it.

## Checking a rule before you keep it

For every rule, name one plausible bug that it would catch. Examples: an off by
one at a boundary, a lost element, a wrong comparison, a stale value. If no
bug comes to mind, the rule is too weak or it mirrors the code. Drop it.
